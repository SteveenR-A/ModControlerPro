use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::AppError;

const NEXUS_GRAPHQL_URL: &str = "https://api.nexusmods.com/v2/graphql";
const NEXUS_REST_V1_URL: &str = "https://api.nexusmods.com/v1";
const USER_AGENT: &str = "ModControlerPro/1.3.1 (Desktop Rust Client)";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusAccountInfo {
    pub user_id: u64,
    pub name: String,
    pub is_premium: bool,
    pub is_supporter: bool,
    #[serde(default)]
    pub profile_url: Option<String>,
    #[serde(default = "default_auth_mode")]
    pub auth_mode: String,
}

fn default_auth_mode() -> String {
    "api_key".to_string()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NexusSort {
    #[default]
    Endorsements,
    Downloads,
    UniqueDownloads,
    Updated,
    Created,
    Name,
    Size,
    LastComment,
    Relevance,
    Random,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NexusSortDirection {
    #[default]
    Desc,
    Asc,
}

impl NexusSortDirection {
    pub fn as_graphql_str(self) -> &'static str {
        match self {
            Self::Desc => "DESC",
            Self::Asc => "ASC",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Desc => "Descendente",
            Self::Asc => "Ascendente",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Desc => Self::Asc,
            Self::Asc => Self::Desc,
        }
    }
}

impl NexusSort {
    pub fn all() -> &'static [NexusSort] {
        &[
            Self::Endorsements,
            Self::Downloads,
            Self::UniqueDownloads,
            Self::Updated,
            Self::Created,
            Self::Name,
            Self::Size,
            Self::LastComment,
            Self::Relevance,
            Self::Random,
        ]
    }

    pub fn supports_direction(self) -> bool {
        !matches!(self, Self::Random)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Endorsements => "Populares (Endorsements)",
            Self::Downloads => "Más descargados",
            Self::UniqueDownloads => "Descargas únicas",
            Self::Updated => "Actualizados",
            Self::Created => "Más nuevos",
            Self::Name => "Nombre",
            Self::Size => "Tamaño",
            Self::LastComment => "Último comentario",
            Self::Relevance => "Relevancia",
            Self::Random => "Aleatorio",
        }
    }

    pub fn as_graphql_sort(self, direction: NexusSortDirection) -> serde_json::Value {
        let dir = direction.as_graphql_str();
        match self {
            Self::Endorsements => json!([{ "endorsements": { "direction": dir } }]),
            Self::Downloads => json!([{ "downloads": { "direction": dir } }]),
            Self::UniqueDownloads => json!([{ "uniqueDownloads": { "direction": dir } }]),
            Self::Updated => json!([{ "updatedAt": { "direction": dir } }]),
            Self::Created => json!([{ "createdAt": { "direction": dir } }]),
            Self::Name => json!([{ "name": { "direction": dir } }]),
            Self::Size => json!([{ "size": { "direction": dir } }]),
            Self::LastComment => json!([{ "lastComment": { "direction": dir } }]),
            Self::Relevance => json!([{ "relevance": { "direction": dir } }]),
            Self::Random => json!([{ "random": {} }]),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NexusAdultFilter {
    #[default]
    Exclude,
    IncludeAll,
    OnlyAdult,
}

impl NexusAdultFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Exclude => "Sin +18",
            Self::IncludeAll => "Con +18",
            Self::OnlyAdult => "Solo +18",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Exclude => Self::IncludeAll,
            Self::IncludeAll => Self::OnlyAdult,
            Self::OnlyAdult => Self::Exclude,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NexusTimeRange {
    #[default]
    Any,
    Last24Hours,
    Last7Days,
    Last30Days,
    Last90Days,
    LastYear,
}

impl NexusTimeRange {
    pub fn all() -> &'static [NexusTimeRange] {
        &[
            Self::Any,
            Self::Last24Hours,
            Self::Last7Days,
            Self::Last30Days,
            Self::Last90Days,
            Self::LastYear,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Cualquier fecha",
            Self::Last24Hours => "Últimas 24 h",
            Self::Last7Days => "Últimos 7 días",
            Self::Last30Days => "Últimos 30 días",
            Self::Last90Days => "Últimos 90 días",
            Self::LastYear => "Último año",
        }
    }

    pub fn min_unix_timestamp(self, now_unix: u64) -> Option<u64> {
        let secs = match self {
            Self::Any => return None,
            Self::Last24Hours => 86_400,
            Self::Last7Days => 7 * 86_400,
            Self::Last30Days => 30 * 86_400,
            Self::Last90Days => 90 * 86_400,
            Self::LastYear => 365 * 86_400,
        };
        Some(now_unix.saturating_sub(secs))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusFacetItem {
    pub name: String,
    pub count: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusGameFacets {
    pub categories: Vec<NexusFacetItem>,
    pub tags: Vec<NexusFacetItem>,
    pub languages: Vec<NexusFacetItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusBrowseFilters {
    pub category: Option<String>,
    pub language: Option<String>,
    pub include_tags: Vec<String>,
    pub exclude_tags: Vec<String>,
    pub author: Option<String>,
    pub uploader: Option<String>,
    pub description: Option<String>,
    pub mod_id: Option<u64>,
    pub adult: NexusAdultFilter,
    pub has_updated: Option<bool>,
    pub supports_vortex: Option<bool>,
    pub direct_download_enabled: Option<bool>,
    pub min_downloads: Option<u64>,
    pub max_downloads: Option<u64>,
    pub min_endorsements: Option<u64>,
    pub max_endorsements: Option<u64>,
    pub min_file_size_kb: Option<u64>,
    pub max_file_size_kb: Option<u64>,
    pub created_within: NexusTimeRange,
    pub updated_within: NexusTimeRange,
}

impl NexusBrowseFilters {
    pub fn active_count(&self) -> usize {
        let mut count = 0;
        if self.category.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            count += 1;
        }
        if self.language.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            count += 1;
        }
        count += self.include_tags.len();
        count += self.exclude_tags.len();
        if self.author.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            count += 1;
        }
        if self.uploader.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            count += 1;
        }
        if self.description.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            count += 1;
        }
        if self.mod_id.is_some() {
            count += 1;
        }
        if self.adult != NexusAdultFilter::Exclude {
            count += 1;
        }
        if self.has_updated.is_some() {
            count += 1;
        }
        if self.supports_vortex.is_some() {
            count += 1;
        }
        if self.direct_download_enabled.is_some() {
            count += 1;
        }
        if self.min_downloads.is_some() || self.max_downloads.is_some() {
            count += 1;
        }
        if self.min_endorsements.is_some() || self.max_endorsements.is_some() {
            count += 1;
        }
        if self.min_file_size_kb.is_some() || self.max_file_size_kb.is_some() {
            count += 1;
        }
        if self.created_within != NexusTimeRange::Any {
            count += 1;
        }
        if self.updated_within != NexusTimeRange::Any {
            count += 1;
        }
        count
    }

    pub fn is_default(&self) -> bool {
        self.active_count() == 0
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NexusBrowseQuery {
    pub game_domain: String,
    pub search: Option<String>,
    pub sort: NexusSort,
    pub sort_direction: NexusSortDirection,
    pub filters: NexusBrowseFilters,
    pub offset: u32,
    pub count: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusModSummary {
    pub mod_id: u64,
    pub game_id: u64,
    pub game_domain: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub summary: String,
    pub picture_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub downloads: u64,
    pub endorsements: u64,
    pub adult_content: bool,
    pub category_name: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusBrowsePage {
    pub total_count: u64,
    pub items: Vec<NexusModSummary>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusModRequirement {
    #[serde(default)]
    pub mod_id: Option<u64>,
    #[serde(default)]
    pub mod_name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub external: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusModFile {
    pub file_id: u64,
    pub name: String,
    pub version: String,
    pub category: String,
    pub size_bytes: u64,
    pub file_name: String,
    pub is_primary: bool,
    pub description: String,
    #[serde(default)]
    pub uploaded_at: Option<i64>,
    #[serde(default)]
    pub virus_status: Option<String>,
    #[serde(default)]
    pub total_downloads: u64,
    #[serde(default)]
    pub unique_downloads: u64,
    #[serde(default)]
    pub changelog: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusModDetail {
    pub summary: NexusModSummary,
    pub description_plain: String,
    pub files: Vec<NexusModFile>,
    pub web_url: String,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub uploader_name: Option<String>,
    #[serde(default)]
    pub unique_downloads: u64,
    #[serde(default)]
    pub virus_status: Option<String>,
    #[serde(default)]
    pub gallery_urls: Vec<String>,
    #[serde(default)]
    pub requirements: Vec<NexusModRequirement>,
    #[serde(default)]
    pub required_by: Vec<NexusModRequirement>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub changelogs: Vec<(String, Vec<String>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NexusDownloadLink {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub short_name: String,
    #[serde(alias = "URI")]
    pub uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NexusEnrichReport {
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredNexusAuth {
    #[serde(default)]
    api_key: String,
    account: NexusAccountInfo,
}

#[derive(Debug, Clone)]
pub struct NexusAuthStore {
    base_dir: PathBuf,
    use_system_keyring: bool,
}

impl NexusAuthStore {
    pub fn new(base_dir: PathBuf) -> Self {
        let use_system_keyring = cfg!(target_os = "linux")
            && crate::engine::platform::app_data_dir()
                .map(|d| d == base_dir)
                .unwrap_or(false);
        Self {
            base_dir,
            use_system_keyring,
        }
    }

    pub fn for_tests(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            use_system_keyring: false,
        }
    }

    fn auth_file_path(&self) -> PathBuf {
        self.base_dir.join("nexus_auth.json")
    }

    pub fn save(&self, api_key: &str, account: &NexusAccountInfo) -> Result<(), AppError> {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            return Err(AppError::Custom("La API Key no puede estar vacía".into()));
        }

        let mut stored_in_keyring = false;
        if self.use_system_keyring {
            stored_in_keyring = try_secret_tool_store(trimmed);
        }

        let payload = StoredNexusAuth {
            api_key: if stored_in_keyring {
                String::new()
            } else {
                trimmed.to_string()
            },
            account: account.clone(),
        };

        let bytes = serde_json::to_vec_pretty(&payload)?;
        let path = self.auth_file_path();
        crate::engine::storage::atomic_write(&path, &bytes)?;
        restrict_file_permissions(&path)?;
        Ok(())
    }

    pub fn load_account(&self) -> Option<NexusAccountInfo> {
        let bytes = fs::read(self.auth_file_path()).ok()?;
        let stored: StoredNexusAuth = serde_json::from_slice(&bytes).ok()?;
        Some(stored.account)
    }

    pub fn load_api_key(&self) -> Option<String> {
        let bytes = fs::read(self.auth_file_path()).ok()?;
        let stored: StoredNexusAuth = serde_json::from_slice(&bytes).ok()?;
        if !stored.api_key.trim().is_empty() {
            return Some(stored.api_key);
        }
        if self.use_system_keyring {
            return try_secret_tool_lookup();
        }
        None
    }

    pub fn clear(&self) -> Result<(), AppError> {
        if self.use_system_keyring {
            let _ = try_secret_tool_clear();
        }
        let path = self.auth_file_path();
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

#[cfg(unix)]
fn restrict_file_permissions(path: &Path) -> Result<(), AppError> {
    use std::os::unix::fs::PermissionsExt;
    let perms = fs::Permissions::from_mode(0o600);
    fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn restrict_file_permissions(_path: &Path) -> Result<(), AppError> {
    Ok(())
}

fn try_secret_tool_store(secret: &str) -> bool {
    use std::io::Write;
    let Ok(mut child) = Command::new("secret-tool")
        .args([
            "store",
            "--label=ModControlerPro Nexus Mods API Key",
            "service",
            "ModControlerPro",
            "account",
            "nexus_mods",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(secret.as_bytes()).is_err() {
            let _ = child.kill();
            return false;
        }
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

fn try_secret_tool_lookup() -> Option<String> {
    let output = Command::new("secret-tool")
        .args(["lookup", "service", "ModControlerPro", "account", "nexus_mods"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if val.is_empty() {
        None
    } else {
        Some(val)
    }
}

fn try_secret_tool_clear() -> bool {
    Command::new("secret-tool")
        .args(["clear", "service", "ModControlerPro", "account", "nexus_mods"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[derive(Clone)]
pub struct NexusClient {
    http: reqwest::Client,
    game_id_cache: Arc<Mutex<HashMap<String, u64>>>,
    facets_cache: Arc<Mutex<HashMap<String, NexusGameFacets>>>,
}

impl Default for NexusClient {
    fn default() -> Self {
        Self::new()
    }
}

impl NexusClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            game_id_cache: Arc::new(Mutex::new(HashMap::new())),
            facets_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn validate_api_key(&self, api_key: &str) -> Result<NexusAccountInfo, AppError> {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            return Err(AppError::Custom("Ingresa una API Key válida de Nexus Mods".into()));
        }

        let resp = self
            .http
            .get(format!("{NEXUS_REST_V1_URL}/users/validate.json"))
            .header("apikey", trimmed)
            .send()
            .await
            .map_err(|e| AppError::Custom(format!("Error conectando con Nexus Mods: {e}")))?;

        let status = resp.status();
        let body = resp
            .text()
            .await
            .map_err(|e| AppError::Custom(format!("Error leyendo respuesta de Nexus: {e}")))?;
        if !status.is_success() {
            if status.as_u16() == 401 {
                return Err(AppError::Custom(
                    "API Key inválida o revocada por Nexus Mods.".into(),
                ));
            }
            return Err(AppError::Custom(format!(
                "Nexus Mods rechazó la validación ({status})."
            )));
        }
        parse_validate_user_response(&body)
    }

    pub async fn browse_mods(
        &self,
        query: &NexusBrowseQuery,
        api_key: Option<&str>,
    ) -> Result<NexusBrowsePage, AppError> {
        let domain = query.game_domain.trim();
        if domain.is_empty() {
            return Err(AppError::Custom(
                "Este juego no tiene un dominio de Nexus Mods configurado.".into(),
            ));
        }

        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let filter_json = build_browse_mods_filter_json(query, now_unix);

        let gql = r#"
            query BrowseMods($filter: ModsFilter, $sort: [ModsSort!], $offset: Int, $count: Int) {
              mods(filter: $filter, sort: $sort, offset: $offset, count: $count) {
                totalCount
                nodes {
                  modId
                  gameId
                  name
                  version
                  author
                  summary
                  pictureUrl
                  thumbnailUrl
                  downloads
                  endorsements
                  adultContent
                  updatedAt
                  modCategory { name }
                  game { id domainName name }
                }
              }
            }
        "#;

        let payload = json!({
            "query": gql,
            "variables": {
                "filter": filter_json,
                "sort": query.sort.as_graphql_sort(query.sort_direction),
                "offset": query.offset,
                "count": query.count.clamp(1, 50),
            }
        });

        let body = self.post_graphql(&payload, api_key).await?;
        parse_browse_mods_response(&body, domain)
    }

    pub async fn fetch_game_facets(
        &self,
        game_domain: &str,
        api_key: Option<&str>,
    ) -> Result<NexusGameFacets, AppError> {
        let domain = game_domain.trim();
        if domain.is_empty() {
            return Err(AppError::Custom(
                "Este juego no tiene un dominio de Nexus Mods configurado.".into(),
            ));
        }
        let cache_key = domain.to_ascii_lowercase();
        if let Ok(guard) = self.facets_cache.lock() {
            if let Some(cached) = guard.get(&cache_key) {
                return Ok(cached.clone());
            }
        }

        let gql = r#"
            query GameFacets($filter: ModsFilter) {
              mods(
                filter: $filter,
                facets: { categoryName: [], tag: [], languageName: [] },
                count: 1
              ) {
                facetsData
              }
            }
        "#;
        let payload = json!({
            "query": gql,
            "variables": {
                "filter": {
                    "gameDomainName": [{ "value": domain, "op": "EQUALS" }]
                }
            }
        });
        let body = self.post_graphql(&payload, api_key).await?;
        let facets = parse_game_facets_response(&body)?;
        if let Ok(mut guard) = self.facets_cache.lock() {
            guard.insert(cache_key, facets.clone());
        }
        Ok(facets)
    }

    async fn resolve_cached_game_id(
        &self,
        game_domain: &str,
        api_key: Option<&str>,
    ) -> Result<u64, AppError> {
        let domain_key = game_domain.trim().to_ascii_lowercase();
        if let Ok(guard) = self.game_id_cache.lock() {
            if let Some(&id) = guard.get(&domain_key) {
                return Ok(id);
            }
        }
        let game_query = json!({
            "query": "query GetGameId($domain: String!) { game(domainName: $domain) { id domainName name } }",
            "variables": { "domain": game_domain }
        });
        let game_body = self.post_graphql(&game_query, api_key).await?;
        let game_id = parse_game_id_response(&game_body, game_domain)?;
        if let Ok(mut guard) = self.game_id_cache.lock() {
            guard.insert(domain_key, game_id);
        }
        Ok(game_id)
    }

    pub async fn get_mod_detail(
        &self,
        game_domain: &str,
        mod_id: u64,
        api_key: Option<&str>,
    ) -> Result<NexusModDetail, AppError> {
        let game_id = self.resolve_cached_game_id(game_domain, api_key).await?;

        let detail_gql = r#"
            query GetModAndFiles($modId: ID!, $gameId: ID!, $modIdInt: Int!, $gameIdInt: Int!) {
              legacyMods(ids: [{gameId: $gameIdInt, modId: $modIdInt}]) {
                nodes {
                  modId
                  gameId
                  name
                  version
                  author
                  summary
                  description
                  pictureUrl
                  thumbnailUrl
                  thumbnailLargeUrl
                  downloads
                  endorsements
                  adultContent
                  createdAt
                  updatedAt
                  tags { name }
                  uploader { name }
                  modCategory { name }
                  modRequirements {
                    nexusRequirements {
                      nodes {
                        modId
                        modName
                        url
                        notes
                        externalRequirement
                      }
                    }
                    modsRequiringThisMod {
                      nodes {
                        modId
                        modName
                        url
                        notes
                        externalRequirement
                      }
                    }
                  }
                }
              }
              modFiles(modId: $modId, gameId: $gameId) {
                fileId
                name
                version
                category
                size
                sizeInBytes
                uri
                primary
                date
                scannedV2
                totalDownloads
                uniqueDownloads
                description
                changelogText
              }
            }
        "#;

        let payload = json!({
            "query": detail_gql,
            "variables": {
                "modId": mod_id.to_string(),
                "gameId": game_id.to_string(),
                "modIdInt": mod_id,
                "gameIdInt": game_id,
            }
        });

        let detail_body = self.post_graphql(&payload, api_key).await?;
        let mut detail = parse_mod_detail_response(&detail_body, game_domain)?;

        if let Some(key) = api_key {
            let changelog_url = format!(
                "{NEXUS_REST_V1_URL}/games/{}/mods/{mod_id}/changelogs.json",
                detail.summary.game_domain
            );
            if let Ok(resp) = self
                .http
                .get(&changelog_url)
                .header("apikey", key)
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(raw) = resp.text().await {
                        let parsed_logs = parse_changelogs_response(&raw);
                        if !parsed_logs.is_empty() {
                            detail.changelogs = parsed_logs;
                        }
                    }
                }
            }
        }

        Ok(detail)
    }

    pub async fn fetch_mods_by_ids(
        &self,
        game_domain: &str,
        mod_ids: &[u64],
        api_key: Option<&str>,
    ) -> Result<Vec<NexusModSummary>, AppError> {
        let domain = game_domain.trim();
        if domain.is_empty() || mod_ids.is_empty() {
            return Ok(Vec::new());
        }
        let gql = r#"
            query BatchMods($filter: ModsFilter, $count: Int) {
              mods(filter: $filter, count: $count) {
                totalCount
                nodes {
                  modId
                  gameId
                  name
                  version
                  author
                  summary
                  pictureUrl
                  thumbnailUrl
                  downloads
                  endorsements
                  adultContent
                  updatedAt
                  modCategory { name }
                  game { id domainName name }
                }
              }
            }
        "#;
        let mut out = Vec::new();
        for chunk in mod_ids.chunks(40) {
            let id_filters: Vec<serde_json::Value> = chunk
                .iter()
                .map(|id| json!({ "value": id.to_string(), "op": "EQUALS" }))
                .collect();
            let payload = json!({
                "query": gql,
                "variables": {
                    "filter": {
                        "gameDomainName": [{ "value": domain, "op": "EQUALS" }],
                        "modId": id_filters
                    },
                    "count": chunk.len().clamp(1, 50)
                }
            });
            let body = self.post_graphql(&payload, api_key).await?;
            let page = parse_browse_mods_response(&body, domain)?;
            out.extend(page.items);
        }
        Ok(out)
    }

    pub async fn get_download_links(
        &self,
        game_domain: &str,
        mod_id: u64,
        file_id: u64,
        api_key: &str,
        nxm_key: Option<&str>,
        nxm_expires: Option<u64>,
    ) -> Result<Vec<NexusDownloadLink>, AppError> {
        let mut endpoint = url::Url::parse(&format!(
            "{NEXUS_REST_V1_URL}/games/{game_domain}/mods/{mod_id}/files/{file_id}/download_link.json"
        ))
        .map_err(|e| AppError::Custom(e.to_string()))?;

        if let (Some(k), Some(exp)) = (nxm_key, nxm_expires) {
            endpoint
                .query_pairs_mut()
                .append_pair("key", k)
                .append_pair("expires", &exp.to_string());
        }

        let resp = self
            .http
            .get(endpoint)
            .header("apikey", api_key.trim())
            .send()
            .await
            .map_err(|e| AppError::Custom(format!("Error solicitando enlace de descarga: {e}")))?;

        let status = resp.status();
        let body = resp
            .text()
            .await
            .map_err(|e| AppError::Custom(format!("Error leyendo enlace CDN de Nexus: {e}")))?;

        if status.as_u16() == 403 {
            return Err(AppError::OperationDenied(
                "Tu cuenta gratuita de Nexus requiere iniciar la descarga desde Nexus Mods (botón 'Mod Manager Download' / nxm://).".into(),
            ));
        }
        if !status.is_success() {
            return Err(AppError::Custom(format!(
                "No se pudo obtener enlace de descarga ({status})."
            )));
        }

        parse_download_links_response(&body)
    }

    pub async fn download_to_path(&self, url: &str, dest: &Path) -> Result<PathBuf, AppError> {
        self.download_to_path_with_progress(url, dest, |_, _| {}).await
    }

    pub async fn download_to_path_with_progress<F>(
        &self,
        url: &str,
        dest: &Path,
        mut on_progress: F,
    ) -> Result<PathBuf, AppError>
    where
        F: FnMut(u64, Option<u64>),
    {
        let parent = dest
            .parent()
            .ok_or_else(|| AppError::Custom("Ruta de destino inválida".into()))?;
        fs::create_dir_all(parent)?;
        let mut resp = self
            .http
            .get(url)
            .timeout(Duration::from_secs(1800))
            .send()
            .await
            .map_err(|e| AppError::Custom(format!("Error descargando archivo de Nexus: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::Custom(format!(
                "Descarga fallida desde CDN de Nexus ({}).",
                resp.status()
            )));
        }

        let total = resp.content_length();
        on_progress(0, total);
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        let mut downloaded: u64 = 0;
        let mut last_reported: u64 = 0;
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| AppError::Custom(format!("Error leyendo bytes descargados: {e}")))?
        {
            staged.write_all(&chunk)?;
            downloaded = downloaded.saturating_add(chunk.len() as u64);
            if downloaded.saturating_sub(last_reported) >= 128 * 1024 {
                last_reported = downloaded;
                on_progress(downloaded, total);
            }
        }
        staged.as_file().sync_all()?;
        staged.persist(dest).map_err(|e| AppError::Io(e.error))?;
        on_progress(downloaded, total.or(Some(downloaded)));
        Ok(dest.to_path_buf())
    }

    pub async fn fetch_image_bytes(&self, url: &str) -> Result<Vec<u8>, AppError> {
        let trimmed = url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
            return Err(AppError::OperationDenied(
                "URL de imagen inválida (solo http/https)".into(),
            ));
        }
        let resp = self
            .http
            .get(trimmed)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| AppError::Custom(format!("Error descargando imagen: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::Custom(format!(
                "No se pudo descargar la imagen ({}).",
                resp.status()
            )));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| AppError::Custom(format!("Error leyendo bytes de imagen: {e}")))?
            .to_vec();
        if bytes.len() > 20 * 1024 * 1024 {
            return Err(AppError::Custom("Imagen demasiado grande (> 20 MB)".into()));
        }
        image::guess_format(&bytes)
            .map_err(|_| AppError::Custom("El archivo descargado no es una imagen válida".into()))?;
        Ok(bytes)
    }

    pub async fn cache_remote_image(
        &self,
        url: &str,
        cache_dir: &Path,
        cache_key: &str,
    ) -> Result<PathBuf, AppError> {
        fs::create_dir_all(cache_dir)?;
        let safe_key: String = cache_key
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        for ext in ["jpg", "png", "webp"] {
            let existing = cache_dir.join(format!("{safe_key}.{ext}"));
            if existing.is_file() {
                return Ok(existing);
            }
        }

        let bytes = self.fetch_image_bytes(url).await?;
        let fmt = image::guess_format(&bytes)
            .map_err(|_| AppError::Custom("Formato de miniatura no reconocido".into()))?;
        let ext = match fmt {
            image::ImageFormat::Png => "png",
            image::ImageFormat::WebP => "webp",
            _ => "jpg",
        };
        let target = cache_dir.join(format!("{safe_key}.{ext}"));
        crate::engine::storage::atomic_write(&target, &bytes)?;
        Ok(target)
    }

    async fn post_graphql(
        &self,
        payload: &serde_json::Value,
        api_key: Option<&str>,
    ) -> Result<String, AppError> {
        let mut req = self
            .http
            .post(NEXUS_GRAPHQL_URL)
            .header("Content-Type", "application/json")
            .json(payload);
        if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
            req = req.header("apikey", key);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| AppError::Custom(format!("Error consultando Nexus GraphQL: {e}")))?;
        let status = resp.status();
        let body = resp
            .text()
            .await
            .map_err(|e| AppError::Custom(format!("Error leyendo respuesta GraphQL: {e}")))?;
        if !status.is_success() {
            return Err(AppError::Custom(format!(
                "Nexus GraphQL devolvió estado {status}."
            )));
        }
        Ok(body)
    }

    pub async fn resolve_game_domain(
        &self,
        game_name: &str,
        api_key: Option<&str>,
    ) -> Result<Option<String>, AppError> {
        let candidates = nexus_game_search_candidates(game_name);
        for candidate in candidates {
            let payload = json!({
                "query": "query SearchGame($name: String!) { games(filter: { name: [{ value: $name, op: WILDCARD }] }, count: 8) { nodes { id domainName name } } }",
                "variables": { "name": candidate }
            });

            let mut req = self
                .http
                .post(NEXUS_GRAPHQL_URL)
                .timeout(Duration::from_secs(6))
                .header("Content-Type", "application/json")
                .json(&payload);
            if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
                req = req.header("apikey", key);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| AppError::Custom(format!("Error buscando juego en Nexus: {e}")))?;
            if !resp.status().is_success() {
                continue;
            }
            let body = resp
                .text()
                .await
                .map_err(|e| AppError::Custom(format!("Error leyendo respuesta Nexus: {e}")))?;
            if let Ok(Some(domain)) = parse_games_lookup_response(&body, &candidate) {
                return Ok(Some(domain));
            }
        }
        Ok(None)
    }
}

pub fn clean_game_title_for_nexus(name: &str) -> String {
    name.replace(['™', '®', '©'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn roman_numerals_to_arabic(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        if ch.is_ascii_alphabetic() {
            let mut end = start + ch.len_utf8();
            while let Some(&(idx, next_ch)) = chars.peek() {
                if next_ch.is_ascii_alphanumeric() {
                    end = idx + next_ch.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
            let token = &s[start..end];
            let replacement = match token.to_ascii_uppercase().as_str() {
                "II" => Some("2"),
                "III" => Some("3"),
                "IV" => Some("4"),
                "V" => Some("5"),
                "VI" => Some("6"),
                "VII" => Some("7"),
                "VIII" => Some("8"),
                "IX" => Some("9"),
                "X" => Some("10"),
                _ => None,
            };
            if let Some(num) = replacement {
                out.push_str(num);
            } else {
                out.push_str(token);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn nexus_game_search_candidates(game_name: &str) -> Vec<String> {
    let base = clean_game_title_for_nexus(game_name);
    if base.len() < 2 {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut push = |candidate: String| {
        let trimmed = candidate.trim().to_string();
        if trimmed.len() >= 2
            && !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&trimmed))
        {
            out.push(trimmed);
        }
    };

    push(base.clone());
    push(roman_numerals_to_arabic(&base));

    if let Some((prefix, _)) = base.split_once(':').or_else(|| base.split_once(" - ")) {
        let prefix_trim = prefix.trim().to_string();
        push(prefix_trim.clone());
        push(roman_numerals_to_arabic(&prefix_trim));
    }

    let suffixes = [
        "Scholar of the First Sin",
        "Game of the Year Edition",
        "Definitive Edition",
        "Anniversary Edition",
        "Director's Cut",
        "Complete Edition",
        "Enhanced Edition",
        "Special Edition",
        "Remastered",
        "GOTY",
    ];
    let mut stripped = base.clone();
    for suffix in suffixes {
        if let Some(pos) = stripped
            .to_ascii_lowercase()
            .rfind(&suffix.to_ascii_lowercase())
        {
            let before = stripped[..pos]
                .trim()
                .trim_end_matches([':', '-', ' '])
                .trim();
            if before.len() >= 2 {
                stripped = before.to_string();
                push(stripped.clone());
                push(roman_numerals_to_arabic(&stripped));
            }
        }
    }

    out
}

pub fn sanitize_nexus_domain_input(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let candidate = if let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
    {
        let (host, path) = rest.split_once('/')?;
        let host_low = host.split(':').next().unwrap_or("").to_ascii_lowercase();
        if !host_low.ends_with("nexusmods.com") {
            return None;
        }
        let seg = path.split('/').find(|s| !s.is_empty())?;
        seg.split(['?', '#']).next().unwrap_or("")
    } else if let Some(rest) = trimmed
        .to_ascii_lowercase()
        .find("nexusmods.com/")
        .map(|idx| &trimmed[idx + "nexusmods.com/".len()..])
    {
        let seg = rest.split('/').find(|s| !s.is_empty())?;
        seg.split(['?', '#']).next().unwrap_or("")
    } else {
        trimmed.trim_matches('/')
    };

    let slug = candidate.trim().to_ascii_lowercase();
    if slug.len() < 2
        || slug.len() > 80
        || !slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return None;
    }
    Some(slug)
}

fn normalize_title_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GamesLookupData {
    games: Option<GamesLookupConnection>,
}

#[derive(Deserialize)]
struct GamesLookupConnection {
    nodes: Vec<GqlGameLookupNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlGameLookupNode {
    #[serde(default)]
    domain_name: String,
    #[serde(default)]
    name: String,
}

pub fn parse_games_lookup_response(raw: &str, game_name: &str) -> Result<Option<String>, AppError> {
    let parsed: GqlResponse<GamesLookupData> = serde_json::from_str(raw)
        .map_err(|e| AppError::Custom(format!("Error parseando juegos Nexus: {e}")))?;
    if let Some(err) = parsed.errors.first() {
        return Err(AppError::Custom(format!("Nexus API: {}", err.message)));
    }
    let nodes = parsed
        .data
        .and_then(|d| d.games)
        .map(|g| g.nodes)
        .unwrap_or_default();
    if nodes.is_empty() {
        return Ok(None);
    }

    let clean = clean_game_title_for_nexus(game_name);
    let target_key = normalize_title_key(&clean);
    let target_arabic_key = normalize_title_key(&roman_numerals_to_arabic(&clean));
    if target_key.is_empty() {
        return Ok(None);
    }

    if let Some(exact) = nodes.iter().find(|n| {
        if n.domain_name.trim().is_empty() {
            return false;
        }
        let k = normalize_title_key(&n.name);
        let k_arabic = normalize_title_key(&roman_numerals_to_arabic(&n.name));
        k == target_key || k == target_arabic_key || k_arabic == target_arabic_key
    }) {
        return Ok(Some(exact.domain_name.trim().to_string()));
    }

    let best = nodes
        .iter()
        .filter(|n| !n.domain_name.trim().is_empty())
        .filter(|n| {
            let k = normalize_title_key(&n.name);
            let k_arabic = normalize_title_key(&roman_numerals_to_arabic(&n.name));
            let matched = [k.as_str(), k_arabic.as_str()].into_iter().any(|cand| {
                [target_key.as_str(), target_arabic_key.as_str()]
                    .into_iter()
                    .any(|tgt| cand.starts_with(tgt) || tgt.starts_with(cand) || cand.contains(tgt))
            });
            matched
        })
        .min_by_key(|n| n.name.len());

    Ok(best.map(|n| n.domain_name.trim().to_string()))
}

#[derive(Deserialize)]
struct ValidateUserRaw {
    user_id: u64,
    name: String,
    #[serde(default)]
    is_premium: bool,
    #[serde(default)]
    is_supporter: bool,
    #[serde(default)]
    profile_url: Option<String>,
}

pub fn parse_validate_user_response(raw: &str) -> Result<NexusAccountInfo, AppError> {
    let parsed: ValidateUserRaw = serde_json::from_str(raw)
        .map_err(|e| AppError::Custom(format!("Respuesta inesperada de Nexus validate: {e}")))?;
    Ok(NexusAccountInfo {
        user_id: parsed.user_id,
        name: parsed.name,
        is_premium: parsed.is_premium,
        is_supporter: parsed.is_supporter,
        profile_url: parsed.profile_url,
        auth_mode: "api_key".to_string(),
    })
}

#[derive(Deserialize)]
struct GqlResponse<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GqlError>,
}

#[derive(Deserialize)]
struct GqlError {
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowseModsData {
    mods: BrowseModsConnection,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowseModsConnection {
    #[serde(default)]
    total_count: u64,
    nodes: Vec<GqlModNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlModNode {
    mod_id: u64,
    #[serde(default)]
    game_id: u64,
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    picture_url: Option<String>,
    #[serde(default)]
    thumbnail_url: Option<String>,
    #[serde(default)]
    thumbnail_large_url: Option<String>,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    endorsements: u64,
    #[serde(default)]
    adult_content: Option<bool>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    tags: Vec<GqlTag>,
    #[serde(default)]
    uploader: Option<GqlUploader>,
    #[serde(default)]
    mod_category: Option<GqlModCategory>,
    #[serde(default)]
    game: Option<GqlGameRef>,
    #[serde(default)]
    mod_requirements: Option<GqlModRequirements>,
}

#[derive(Deserialize)]
struct GqlUploader {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum GqlTag {
    Named {
        #[serde(default)]
        name: String,
    },
    Plain(String),
}

impl GqlTag {
    fn name(&self) -> &str {
        match self {
            GqlTag::Named { name } => name.as_str(),
            GqlTag::Plain(name) => name.as_str(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlModRequirements {
    #[serde(default)]
    nexus_requirements: Option<GqlNexusRequirementsPage>,
    #[serde(default)]
    mods_requiring_this_mod: Option<GqlNexusRequirementsPage>,
}

#[derive(Deserialize)]
struct GqlNexusRequirementsPage {
    #[serde(default)]
    nodes: Vec<GqlModRequirementNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlModRequirementNode {
    #[serde(default)]
    mod_id: Option<serde_json::Value>,
    #[serde(default)]
    mod_name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    external_requirement: bool,
}

#[derive(Deserialize)]
struct GqlModCategory {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlGameRef {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    domain_name: String,
}

#[derive(Deserialize)]
struct GameLookupData {
    game: Option<GqlGameRef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModDetailData {
    #[serde(default)]
    legacy_mods: Option<BrowseModsConnection>,
    #[serde(default)]
    mods: Option<BrowseModsConnection>,
    #[serde(default)]
    mod_files: Vec<GqlModFileNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlModFileNode {
    file_id: u64,
    name: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    size_in_bytes: Option<serde_json::Value>,
    #[serde(default)]
    uri: Option<String>,
    #[serde(default)]
    primary: Option<i64>,
    #[serde(default)]
    date: Option<i64>,
    #[serde(default)]
    scanned_v2: Option<String>,
    #[serde(default)]
    total_downloads: Option<u64>,
    #[serde(default)]
    unique_downloads: Option<u64>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    changelog_text: Option<serde_json::Value>,
}

fn parse_changelog_text(val: Option<&serde_json::Value>) -> Option<String> {
    let joined = match val? {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(arr) => arr
            .iter()
            .filter_map(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return None,
    };
    let clean = sanitize_bbcode_to_text(&joined);
    (!clean.trim().is_empty()).then_some(clean)
}

fn node_to_summary(node: GqlModNode, fallback_domain: &str) -> NexusModSummary {
    let game_domain = node
        .game
        .as_ref()
        .map(|g| g.domain_name.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_domain.to_string());
    let game_id = node
        .game
        .as_ref()
        .map(|g| g.id)
        .filter(|id| *id > 0)
        .unwrap_or(node.game_id);

    NexusModSummary {
        mod_id: node.mod_id,
        game_id,
        game_domain,
        name: node.name,
        version: node.version,
        author: node.author.unwrap_or_else(|| "Autor".to_string()),
        summary: sanitize_bbcode_to_text(&node.summary),
        picture_url: node.picture_url,
        thumbnail_url: node.thumbnail_url,
        downloads: node.downloads,
        endorsements: node.endorsements,
        adult_content: node.adult_content.unwrap_or(false),
        category_name: node.mod_category.map(|c| c.name),
        updated_at: node.updated_at,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameFacetsData {
    mods: GameFacetsConnection,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameFacetsConnection {
    #[serde(default)]
    facets_data: Option<serde_json::Value>,
}

fn push_string_filter(
    filter: &mut serde_json::Map<String, serde_json::Value>,
    field: &str,
    raw: Option<&str>,
    allow_wildcard: bool,
) {
    let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    let op = if allow_wildcard && val.chars().count() >= 2 {
        "WILDCARD"
    } else {
        "EQUALS"
    };
    filter.insert(field.to_string(), json!([{ "value": val, "op": op }]));
}

fn push_int_range_filter(
    filter: &mut serde_json::Map<String, serde_json::Value>,
    field: &str,
    min_val: Option<u64>,
    max_val: Option<u64>,
) {
    let mut clauses = Vec::new();
    if let Some(v) = min_val {
        clauses.push(json!({ "value": v.min(i32::MAX as u64), "op": "GTE" }));
    }
    if let Some(v) = max_val {
        clauses.push(json!({ "value": v.min(i32::MAX as u64), "op": "LTE" }));
    }
    if !clauses.is_empty() {
        filter.insert(field.to_string(), serde_json::Value::Array(clauses));
    }
}

fn push_bool_filter(
    filter: &mut serde_json::Map<String, serde_json::Value>,
    field: &str,
    val: Option<bool>,
) {
    if let Some(b) = val {
        filter.insert(field.to_string(), json!([{ "value": b, "op": "EQUALS" }]));
    }
}

pub fn build_browse_mods_filter_json(
    query: &NexusBrowseQuery,
    now_unix: u64,
) -> serde_json::Value {
    let mut filter = serde_json::Map::new();
    filter.insert(
        "gameDomainName".to_string(),
        json!([{ "value": query.game_domain.trim(), "op": "EQUALS" }]),
    );

    push_string_filter(&mut filter, "name", query.search.as_deref(), true);

    let f = &query.filters;
    push_string_filter(&mut filter, "categoryName", f.category.as_deref(), false);
    push_string_filter(&mut filter, "languageName", f.language.as_deref(), false);
    push_string_filter(&mut filter, "author", f.author.as_deref(), true);
    push_string_filter(&mut filter, "uploader", f.uploader.as_deref(), true);

    if let Some(desc) = f
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        filter.insert(
            "description".to_string(),
            json!([{ "value": desc, "op": "MATCHES" }]),
        );
    }

    if let Some(mod_id) = f.mod_id {
        filter.insert(
            "modId".to_string(),
            json!([{ "value": mod_id.to_string(), "op": "EQUALS" }]),
        );
    }

    let mut tag_clauses = Vec::new();
    for t in &f.include_tags {
        let trimmed = t.trim();
        if !trimmed.is_empty() {
            tag_clauses.push(json!({ "value": trimmed, "op": "EQUALS" }));
        }
    }
    for t in &f.exclude_tags {
        let trimmed = t.trim();
        if !trimmed.is_empty() {
            tag_clauses.push(json!({ "value": trimmed, "op": "NOT_EQUALS" }));
        }
    }
    if !tag_clauses.is_empty() {
        filter.insert("tag".to_string(), serde_json::Value::Array(tag_clauses));
    }

    match f.adult {
        NexusAdultFilter::Exclude => {
            filter.insert(
                "adultContent".to_string(),
                json!([{ "value": false, "op": "EQUALS" }]),
            );
        }
        NexusAdultFilter::OnlyAdult => {
            filter.insert(
                "adultContent".to_string(),
                json!([{ "value": true, "op": "EQUALS" }]),
            );
        }
        NexusAdultFilter::IncludeAll => {}
    }

    push_bool_filter(&mut filter, "hasUpdated", f.has_updated);
    push_bool_filter(&mut filter, "supportsVortex", f.supports_vortex);
    push_bool_filter(&mut filter, "directDownloadEnabled", f.direct_download_enabled);

    push_int_range_filter(&mut filter, "downloads", f.min_downloads, f.max_downloads);
    push_int_range_filter(
        &mut filter,
        "endorsements",
        f.min_endorsements,
        f.max_endorsements,
    );
    push_int_range_filter(
        &mut filter,
        "fileSize",
        f.min_file_size_kb,
        f.max_file_size_kb,
    );

    if let Some(ts) = f.created_within.min_unix_timestamp(now_unix) {
        filter.insert(
            "createdAt".to_string(),
            json!([{ "value": ts.to_string(), "op": "GTE" }]),
        );
    }
    if let Some(ts) = f.updated_within.min_unix_timestamp(now_unix) {
        filter.insert(
            "updatedAt".to_string(),
            json!([{ "value": ts.to_string(), "op": "GTE" }]),
        );
    }

    serde_json::Value::Object(filter)
}

fn parse_facet_bucket(map_val: Option<&serde_json::Value>) -> Vec<NexusFacetItem> {
    let Some(obj) = map_val.and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    let mut items: Vec<NexusFacetItem> = obj
        .iter()
        .filter_map(|(name, count_val)| {
            let trimmed = name.trim();
            let count = count_val.as_u64()?;
            if trimmed.is_empty() || count == 0 {
                return None;
            }
            Some(NexusFacetItem {
                name: trimmed.to_string(),
                count,
            })
        })
        .collect();
    items.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    items
}

pub fn parse_game_facets_response(raw: &str) -> Result<NexusGameFacets, AppError> {
    let parsed: GqlResponse<GameFacetsData> = serde_json::from_str(raw)
        .map_err(|e| AppError::Custom(format!("Error parseando facetas Nexus: {e}")))?;
    if let Some(err) = parsed.errors.first() {
        return Err(AppError::Custom(format!("Nexus API: {}", err.message)));
    }
    let data = parsed
        .data
        .ok_or_else(|| AppError::Custom("Respuesta vacía de facetas Nexus".into()))?;
    let Some(facets_obj) = data.mods.facets_data.as_ref().and_then(|v| v.as_object()) else {
        return Ok(NexusGameFacets::default());
    };
    Ok(NexusGameFacets {
        categories: parse_facet_bucket(facets_obj.get("categoryName")),
        tags: parse_facet_bucket(facets_obj.get("tag")),
        languages: parse_facet_bucket(facets_obj.get("languageName")),
    })
}

pub fn parse_browse_mods_response(raw: &str, domain: &str) -> Result<NexusBrowsePage, AppError> {
    let parsed: GqlResponse<BrowseModsData> = serde_json::from_str(raw)
        .map_err(|e| AppError::Custom(format!("Error parseando catálogo Nexus: {e}")))?;
    if let Some(err) = parsed.errors.first() {
        return Err(AppError::Custom(format!("Nexus API: {}", err.message)));
    }
    let data = parsed
        .data
        .ok_or_else(|| AppError::Custom("Respuesta vacía de Nexus Mods".into()))?;
    let expected_domain = domain.trim().to_ascii_lowercase();
    Ok(NexusBrowsePage {
        total_count: data.mods.total_count,
        items: data
            .mods
            .nodes
            .into_iter()
            .filter(|n| {
                n.game
                    .as_ref()
                    .map(|g| g.domain_name.trim())
                    .filter(|s| !s.is_empty())
                    .is_none_or(|d| d.eq_ignore_ascii_case(&expected_domain))
            })
            .map(|n| node_to_summary(n, domain))
            .collect(),
    })
}

pub fn parse_game_id_response(raw: &str, domain: &str) -> Result<u64, AppError> {
    let parsed: GqlResponse<GameLookupData> = serde_json::from_str(raw)
        .map_err(|e| AppError::Custom(format!("Error parseando juego Nexus: {e}")))?;
    if let Some(err) = parsed.errors.first() {
        return Err(AppError::Custom(format!("Nexus API: {}", err.message)));
    }
    parsed
        .data
        .and_then(|d| d.game)
        .map(|g| g.id)
        .filter(|id| *id > 0)
        .ok_or_else(|| AppError::NotFound(format!("Juego '{domain}' no encontrado en Nexus Mods")))
}

fn parse_size_bytes(size_in_bytes: Option<&serde_json::Value>, size_kb: u64) -> u64 {
    if let Some(v) = size_in_bytes {
        if let Some(n) = v.as_u64() {
            return n;
        }
        if let Some(s) = v.as_str() {
            if let Ok(n) = s.parse::<u64>() {
                return n;
            }
        }
    }
    size_kb.saturating_mul(1024)
}

fn category_rank(cat: &str) -> u8 {
    match cat.to_ascii_uppercase().as_str() {
        "MAIN" => 0,
        "UPDATE" => 1,
        "OPTIONAL" => 2,
        "MISCELLANEOUS" => 3,
        "OLD_VERSION" => 4,
        _ => 5,
    }
}

fn parse_req_mod_id(val: Option<&serde_json::Value>) -> Option<u64> {
    let v = val?;
    let parsed = match v {
        serde_json::Value::Number(n) => n.as_u64(),
        serde_json::Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }?;
    (parsed > 0).then_some(parsed)
}

fn push_unique_http_url(out: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return;
    }
    if !out.iter().any(|u| u == trimmed) && out.len() < 16 {
        out.push(trimmed.to_string());
    }
}

fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host);
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

fn host_matches(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// Dominios de donación, apoyo o redes sociales que nunca son capturas del mod.
fn is_support_or_social_url(url: &str) -> bool {
    const HOSTS: &[&str] = &[
        "ko-fi.com",
        "kofi.com",
        "buymeacoffee.com",
        "patreon.com",
        "paypal.com",
        "paypal.me",
        "discord.gg",
        "discord.com",
        "youtube.com",
        "youtu.be",
        "twitch.tv",
        "twitter.com",
        "x.com",
        "instagram.com",
        "facebook.com",
        "tiktok.com",
        "venmo.com",
        "cash.app",
        "liberapay.com",
        "subscribestar.com",
        "gofundme.com",
        "bsky.app",
        "tumblr.com",
    ];
    url_host(url).is_some_and(|host| HOSTS.iter().any(|d| host_matches(&host, d)))
}

/// Detecta imágenes que son logotipos, botones o banners de apoyo en vez de capturas.
fn is_branding_image(url: &str) -> bool {
    if is_support_or_social_url(url) {
        return true;
    }
    let lower = url.to_ascii_lowercase();
    let path = lower.split(['?', '#']).next().unwrap_or(&lower);
    if path.ends_with(".svg") {
        return true;
    }
    const KEYWORDS: &[&str] = &[
        "buymeacoffee",
        "buy-me-a-coffee",
        "ko-fi",
        "kofi",
        "patreon",
        "paypal",
        "donat",
        "logo",
        "banner",
        "button",
        "badge",
        "signature",
        "subscribe",
        "discord",
        "youtube",
        "twitch",
    ];
    KEYWORDS.iter().any(|k| path.contains(k))
}

/// Elimina enlaces de apoyo/redes que envuelven imágenes de marca (Ko-fi, Patreon…).
fn strip_support_links(raw: &str) -> String {
    use std::sync::OnceLock;
    static RE_BB: OnceLock<Regex> = OnceLock::new();
    static RE_HTML: OnceLock<Regex> = OnceLock::new();
    let re_bb = RE_BB.get_or_init(|| Regex::new(r#"(?is)\[url=([^\]\s]+)\](.*?)\[/url\]"#).unwrap());
    let re_html = RE_HTML
        .get_or_init(|| Regex::new(r#"(?is)<a\s[^>]*href=['"]([^'"]+)['"][^>]*>.*?</a>"#).unwrap());
    let cleaned = re_bb.replace_all(raw, |caps: &regex::Captures| {
        if is_support_or_social_url(&caps[1]) {
            String::new()
        } else {
            caps[0].to_string()
        }
    });
    re_html
        .replace_all(&cleaned, |caps: &regex::Captures| {
            if is_support_or_social_url(&caps[1]) {
                String::new()
            } else {
                caps[0].to_string()
            }
        })
        .into_owned()
}

fn extract_gallery_urls(
    picture_url: Option<&str>,
    thumbnail_large_url: Option<&str>,
    raw_description: &str,
) -> Vec<String> {
    use std::sync::OnceLock;
    static RE_BB_IMG: OnceLock<Regex> = OnceLock::new();
    static RE_HTML_IMG: OnceLock<Regex> = OnceLock::new();
    let mut urls = Vec::new();
    if let Some(pic) = picture_url {
        push_unique_http_url(&mut urls, pic);
    } else if let Some(large) = thumbnail_large_url {
        push_unique_http_url(&mut urls, large);
    }

    let description = strip_support_links(raw_description);
    let re_bb = RE_BB_IMG.get_or_init(|| Regex::new(r#"(?is)\[img\](https?://[^\s\[]+)\[/img\]"#).unwrap());
    for cap in re_bb.captures_iter(&description) {
        if let Some(m) = cap.get(1) {
            let candidate = m.as_str();
            if !is_branding_image(candidate) {
                push_unique_http_url(&mut urls, candidate);
            }
        }
    }
    let re_html = RE_HTML_IMG
        .get_or_init(|| Regex::new(r#"(?is)<img[^>]+src=['"](https?://[^'"]+)['"]"#).unwrap());
    for cap in re_html.captures_iter(&description) {
        if let Some(m) = cap.get(1) {
            let candidate = m.as_str();
            if !is_branding_image(candidate) {
                push_unique_http_url(&mut urls, candidate);
            }
        }
    }
    urls
}

pub fn format_unix_date(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let days = ts.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let doe = (days - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    const MONTHS: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    let mon = MONTHS.get((m as usize).saturating_sub(1)).copied().unwrap_or("?");
    format!("{d:02} {mon} {year}")
}

pub fn format_nexus_iso_date(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let date_part = trimmed.split('T').next().unwrap_or(trimmed);
    let mut parts = date_part.split('-');
    if let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) {
        if let (Ok(mi), Ok(di)) = (m.parse::<usize>(), d.parse::<u32>()) {
            const MONTHS: [&str; 12] = [
                "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
            ];
            if (1..=12).contains(&mi) {
                return format!("{di:02} {} {y}", MONTHS[mi - 1]);
            }
        }
    }
    trimmed.to_string()
}

pub fn parse_mod_detail_response(raw: &str, domain: &str) -> Result<NexusModDetail, AppError> {
    let parsed: GqlResponse<ModDetailData> = serde_json::from_str(raw)
        .map_err(|e| AppError::Custom(format!("Error parseando detalle Nexus: {e}")))?;
    if let Some(err) = parsed.errors.first() {
        return Err(AppError::Custom(format!("Nexus API: {}", err.message)));
    }
    let data = parsed
        .data
        .ok_or_else(|| AppError::Custom("Detalle vacío desde Nexus Mods".into()))?;
    let node = data
        .legacy_mods
        .or(data.mods)
        .and_then(|m| m.nodes.into_iter().next())
        .ok_or_else(|| AppError::NotFound("Mod no encontrado en Nexus Mods".into()))?;
    let raw_desc = node.description.as_deref().unwrap_or(&node.summary);
    let description_plain = sanitize_bbcode_to_text(raw_desc);
    let created_at = node.created_at.clone();
    let updated_at = node.updated_at.clone();
    let uploader_name = node
        .uploader
        .as_ref()
        .map(|u| u.name.trim().to_string())
        .filter(|s| !s.is_empty());
    let gallery_urls = extract_gallery_urls(
        node.picture_url.as_deref(),
        node.thumbnail_large_url.as_deref(),
        raw_desc,
    );
    let map_req_page = |page: Option<&GqlNexusRequirementsPage>| -> Vec<NexusModRequirement> {
        page.map(|p| {
            p.nodes
                .iter()
                .filter(|r| !r.mod_name.trim().is_empty())
                .map(|r| NexusModRequirement {
                    mod_id: parse_req_mod_id(r.mod_id.as_ref()),
                    mod_name: r.mod_name.clone(),
                    url: r.url.clone().filter(|u| !u.trim().is_empty()),
                    notes: sanitize_bbcode_to_text(r.notes.as_deref().unwrap_or("")),
                    external: r.external_requirement,
                })
                .collect()
        })
        .unwrap_or_default()
    };
    let requirements = map_req_page(
        node.mod_requirements
            .as_ref()
            .and_then(|mr| mr.nexus_requirements.as_ref()),
    );
    let required_by = map_req_page(
        node.mod_requirements
            .as_ref()
            .and_then(|mr| mr.mods_requiring_this_mod.as_ref()),
    );
    let tags: Vec<String> = node
        .tags
        .iter()
        .map(|t| t.name().trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();

    let summary = node_to_summary(node, domain);
    let web_url = format!(
        "https://www.nexusmods.com/{}/mods/{}",
        summary.game_domain, summary.mod_id
    );

    let all_files: Vec<NexusModFile> = data
        .mod_files
        .into_iter()
        .map(|f| NexusModFile {
            file_id: f.file_id,
            name: f.name,
            version: f.version.unwrap_or_default(),
            category: f.category.unwrap_or_default(),
            size_bytes: parse_size_bytes(f.size_in_bytes.as_ref(), f.size.unwrap_or(0)),
            file_name: f.uri.unwrap_or_default(),
            is_primary: f.primary.unwrap_or(0) == 1,
            description: sanitize_bbcode_to_text(f.description.as_deref().unwrap_or("")),
            uploaded_at: f.date.filter(|d| *d > 0),
            virus_status: f.scanned_v2.filter(|s| !s.trim().is_empty()),
            total_downloads: f.total_downloads.unwrap_or(0),
            unique_downloads: f.unique_downloads.unwrap_or(0),
            changelog: parse_changelog_text(f.changelog_text.as_ref()),
        })
        .collect();

    let mut active_files: Vec<NexusModFile> = all_files
        .iter()
        .filter(|f| {
            let c = f.category.to_ascii_uppercase();
            c != "ARCHIVED" && c != "DELETED"
        })
        .cloned()
        .collect();
    if active_files.is_empty() {
        active_files = all_files;
    }

    active_files.sort_by(|a, b| {
        category_rank(&a.category)
            .cmp(&category_rank(&b.category))
            .then(b.is_primary.cmp(&a.is_primary))
            .then(b.file_id.cmp(&a.file_id))
    });

    let unique_downloads = active_files
        .iter()
        .map(|f| f.unique_downloads)
        .max()
        .unwrap_or(0);
    let virus_status = active_files
        .iter()
        .find(|f| f.is_primary)
        .and_then(|f| f.virus_status.clone())
        .or_else(|| active_files.iter().find_map(|f| f.virus_status.clone()));

    let changelogs: Vec<(String, Vec<String>)> = active_files
        .iter()
        .filter_map(|f| {
            f.changelog.as_ref().map(|c| {
                let ver = if f.version.trim().is_empty() {
                    f.name.clone()
                } else {
                    f.version.clone()
                };
                let lines = c
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(ToString::to_string)
                    .collect();
                (ver, lines)
            })
        })
        .collect();

    Ok(NexusModDetail {
        summary,
        description_plain,
        files: active_files,
        web_url,
        created_at,
        updated_at,
        uploader_name,
        unique_downloads,
        virus_status,
        gallery_urls,
        requirements,
        required_by,
        tags,
        changelogs,
    })
}

pub fn parse_changelogs_response(raw: &str) -> Vec<(String, Vec<String>)> {
    let Ok(map) = serde_json::from_str::<HashMap<String, Vec<String>>>(raw) else {
        return Vec::new();
    };
    let mut entries: Vec<(String, Vec<String>)> = map
        .into_iter()
        .map(|(ver, lines)| {
            let clean_lines: Vec<String> = lines
                .into_iter()
                .map(|l| sanitize_bbcode_to_text(&l))
                .filter(|l| !l.is_empty())
                .collect();
            (ver, clean_lines)
        })
        .filter(|(_, lines)| !lines.is_empty())
        .collect();
    entries.sort_by(|a, b| {
        if is_version_newer(Some(&a.0), &b.0) {
            std::cmp::Ordering::Greater
        } else if is_version_newer(Some(&b.0), &a.0) {
            std::cmp::Ordering::Less
        } else {
            b.0.cmp(&a.0)
        }
    });
    entries
}

pub fn parse_download_links_response(raw: &str) -> Result<Vec<NexusDownloadLink>, AppError> {
    let links: Vec<NexusDownloadLink> = serde_json::from_str(raw)
        .map_err(|e| AppError::Custom(format!("Error parseando CDN de Nexus: {e}")))?;
    if links.is_empty() {
        return Err(AppError::Custom(
            "Nexus Mods no devolvió espejos de descarga disponibles.".into(),
        ));
    }
    Ok(links)
}

pub fn sanitize_bbcode_to_text(raw: &str) -> String {
    let mut s = raw
        .replace("<br />", "\n")
        .replace("<br/>", "\n")
        .replace("<br>", "\n")
        .replace("</p>", "\n")
        .replace("</li>", "\n")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&#38;", "&")
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&#92;", "\\")
        .replace("&#47;", "/")
        .replace("&nbsp;", " ");

    use std::sync::OnceLock;
    static RE_URL: OnceLock<Regex> = OnceLock::new();
    static RE_HTML: OnceLock<Regex> = OnceLock::new();
    static RE_BB: OnceLock<Regex> = OnceLock::new();
    static RE_LINES: OnceLock<Regex> = OnceLock::new();

    let re_url = RE_URL.get_or_init(|| Regex::new(r#"(?is)\[url=([^\]]+)\](.*?)\[/url\]"#).unwrap());
    let re_html = RE_HTML.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let re_bb = RE_BB.get_or_init(|| Regex::new(r"\[/?[a-zA-Z0-9*=_#:;/.\-?%&+@!~]+\]").unwrap());
    let re_lines = RE_LINES.get_or_init(|| Regex::new(r"\n{3,}").unwrap());

    s = re_url
        .replace_all(&s, |caps: &regex::Captures| {
            let href = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
            let label = caps.get(2).map(|m| m.as_str().trim()).unwrap_or("");
            if label.is_empty() || label.eq_ignore_ascii_case(href) {
                href.to_string()
            } else {
                format!("{label} ({href})")
            }
        })
        .into_owned();
    s = re_html.replace_all(&s, "").into_owned();
    s = re_bb.replace_all(&s, "").into_owned();
    s = re_lines.replace_all(&s, "\n\n").into_owned();
    s.trim().to_string()
}

pub fn format_nexus_version(ver: &str) -> String {
    let trimmed = ver.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('v') || trimmed.starts_with('V') {
        trimmed.to_string()
    } else {
        format!("v{trimmed}")
    }
}

fn version_tokens(raw: &str) -> Vec<String> {
    raw.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '_', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

pub fn is_version_newer(installed: Option<&str>, remote: &str) -> bool {
    let Some(inst_raw) = installed.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let rem_raw = remote.trim();
    if rem_raw.is_empty() {
        return false;
    }
    let inst = version_tokens(inst_raw);
    let rem = version_tokens(rem_raw);
    if inst.is_empty() || rem.is_empty() || inst == rem {
        return false;
    }
    let max_len = inst.len().max(rem.len());
    for i in 0..max_len {
        let a = inst.get(i).map(String::as_str).unwrap_or("0");
        let b = rem.get(i).map(String::as_str).unwrap_or("0");
        match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(na), Ok(nb)) => {
                if nb != na {
                    return nb > na;
                }
            }
            _ => {
                if b != a {
                    return b > a;
                }
            }
        }
    }
    false
}

pub fn is_nxm_protocol_registered() -> bool {
    #[cfg(target_os = "linux")]
    {
        let apps_dir = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .map(|d| d.join("applications"));
        let Some(desktop_path) = apps_dir.map(|d| d.join("mod-controler-pro-nxm.desktop")) else {
            return false;
        };
        let Ok(content) = fs::read_to_string(&desktop_path) else {
            return false;
        };
        return std::env::current_exe()
            .ok()
            .and_then(|p| p.to_str().map(|s| content.contains(s)))
            .unwrap_or(true);
    }
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        return RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Software\\Classes\\nxm\\shell\\open\\command")
            .is_ok();
    }
    #[allow(unreachable_code)]
    false
}

pub fn extract_nexus_mod_id_from_filename(filename: &str) -> Option<u64> {
    static RE_MOD_ID: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    let re = RE_MOD_ID.get_or_init(|| Regex::new(r"-(\d{1,9})-\d+(?:-\d+)*$").unwrap());
    re.captures(stem)
        .and_then(|caps| caps.get(1))
        .and_then(|m| m.as_str().parse::<u64>().ok())
}

pub fn register_nxm_protocol() -> Result<String, AppError> {
    let exe = std::env::current_exe().map_err(|e| AppError::Custom(e.to_string()))?;
    let exe_str = exe.to_string_lossy().to_string();

    #[cfg(target_os = "linux")]
    {
        let apps_dir = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .ok_or_else(|| AppError::Custom("No se encontró directorio XDG de aplicaciones".into()))?
            .join("applications");
        fs::create_dir_all(&apps_dir)?;
        let desktop_path = apps_dir.join("mod-controler-pro-nxm.desktop");
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=Mod Controler Pro (NXM Handler)\nExec=\"{exe_str}\" --nxm %u\nTerminal=false\nNoDisplay=true\nMimeType=x-scheme-handler/nxm;\n"
        );
        crate::engine::storage::atomic_write(&desktop_path, content.as_bytes())?;
        let status = Command::new("xdg-mime")
            .args([
                "default",
                "mod-controler-pro-nxm.desktop",
                "x-scheme-handler/nxm",
            ])
            .status();
        return match status {
            Ok(s) if s.success() => Ok(format!(
                "Protocolo nxm:// registrado en {}",
                desktop_path.display()
            )),
            _ => Ok(format!(
                "Archivo .desktop creado en {} (ejecuta xdg-mime si tu escritorio no lo asocia automáticamente).",
                desktop_path.display()
            )),
        };
    }

    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu.create_subkey("Software\\Classes\\nxm")?;
        key.set_value("", &"URL:Nexus Mod Protocol")?;
        key.set_value("URL Protocol", &"")?;
        let (cmd_key, _) = key.create_subkey("shell\\open\\command")?;
        cmd_key.set_value("", &format!("\"{exe_str}\" --nxm \"%1\""))?;
        return Ok("Protocolo nxm:// registrado en el Registro de Windows (HKCU).".into());
    }

    #[allow(unreachable_code)]
    Ok("Registro de protocolo nxm:// no disponible en esta plataforma.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_graphql_browse_response() {
        let json_raw = r#"{
          "data": {
            "mods": {
              "totalCount": 3269,
              "nodes": [
                {
                  "modId": 1496,
                  "gameId": 7804,
                  "name": "CNS - Custom Nanosuit System",
                  "version": "2.2",
                  "author": "DekitaRPG",
                  "summary": "CNS - Allows custom nanosuits &lt;3",
                  "pictureUrl": "https://staticdelivery.nexusmods.com/mods/7804/images/1496/cover.jpg",
                  "thumbnailUrl": "https://staticdelivery.nexusmods.com/mods/7804/images/thumbnails/1496/thumb.jpg",
                  "downloads": 848189,
                  "endorsements": 13747,
                  "adultContent": false,
                  "updatedAt": "2026-02-14T18:31:37Z",
                  "modCategory": { "name": "User Interface" },
                  "game": { "id": 7804, "domainName": "stellarblade" }
                }
              ]
            }
          }
        }"#;
        let page = parse_browse_mods_response(json_raw, "stellarblade").unwrap();
        assert_eq!(page.total_count, 3269);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].mod_id, 1496);
        assert_eq!(page.items[0].summary, "CNS - Allows custom nanosuits <3");
        assert_eq!(page.items[0].category_name.as_deref(), Some("User Interface"));
    }

    #[test]
    fn parses_graphql_detail_and_prioritizes_main_files() {
        let json_raw = r#"{
          "data": {
            "mods": {
              "nodes": [
                {
                  "modId": 1496,
                  "gameId": 7804,
                  "name": "CNS - Custom Nanosuit System",
                  "version": "2.2",
                  "author": "DekitaRPG",
                  "summary": "Summary",
                  "description": "[b]Hello[/b]<br />World &amp; More",
                  "pictureUrl": "https://example.com/pic.jpg",
                  "thumbnailUrl": "https://example.com/thumb.jpg",
                  "downloads": 100,
                  "endorsements": 50,
                  "adultContent": false,
                  "game": { "id": 7804, "domainName": "stellarblade" }
                }
              ]
            },
            "modFiles": [
              {
                "fileId": 6859,
                "name": "Old",
                "version": "1.0",
                "category": "ARCHIVED",
                "size": 100,
                "sizeInBytes": "102400",
                "uri": "Old-1496-1-0.zip",
                "primary": 0,
                "description": ""
              },
              {
                "fileId": 7499,
                "name": "Optional Suit",
                "version": "1.6",
                "category": "OPTIONAL",
                "size": 500,
                "sizeInBytes": "512000",
                "uri": "Opt-1496-1-6.zip",
                "primary": 0,
                "description": "Opt"
              },
              {
                "fileId": 13020,
                "name": "CustomNanosuitSystem",
                "version": "2.2",
                "category": "MAIN",
                "size": 8126,
                "sizeInBytes": "8321143",
                "uri": "CustomNanosuitSystem-1496-2-2-1771093897.zip",
                "primary": 1,
                "description": "Main file"
              }
            ]
          }
        }"#;
        let detail = parse_mod_detail_response(json_raw, "stellarblade").unwrap();
        assert_eq!(detail.description_plain, "Hello\nWorld & More");
        assert_eq!(detail.files.len(), 2);
        assert_eq!(detail.files[0].file_id, 13020);
        assert_eq!(detail.files[0].size_bytes, 8_321_143);
        assert!(detail.files[0].is_primary);
    }

    #[test]
    fn parses_validate_and_download_links_and_filenames() {
        let user = parse_validate_user_response(
            r#"{"user_id":42,"name":"Androw","is_premium":true,"is_supporter":true}"#,
        )
        .unwrap();
        assert_eq!(user.user_id, 42);
        assert!(user.is_premium);

        let links = parse_download_links_response(
            r#"[{"name":"Nexus CDN","short_name":"CDN","URI":"https://cf-files.nexusmods.com/file.zip"},{"name":"Mirror","short_name":"M","uri":"https://mirror.nexusmods.com/file.zip"}]"#,
        )
        .unwrap();
        assert_eq!(links[0].uri, "https://cf-files.nexusmods.com/file.zip");
        assert_eq!(links[1].uri, "https://mirror.nexusmods.com/file.zip");

        assert_eq!(
            extract_nexus_mod_id_from_filename("CustomNanosuitSystem-1496-2-2-1771093897.zip"),
            Some(1496)
        );
        assert_eq!(
            extract_nexus_mod_id_from_filename("2B YoRHa Dress-157-1-0.7z"),
            Some(157)
        );
    }

    #[test]
    fn auth_store_roundtrip_sets_restricted_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let store = NexusAuthStore::for_tests(dir.path().to_path_buf());
        let account = NexusAccountInfo {
            user_id: 99,
            name: "Tester".to_string(),
            is_premium: false,
            is_supporter: false,
            profile_url: None,
            auth_mode: "api_key".to_string(),
        };
        store.save("secret-key-123", &account).unwrap();
        assert_eq!(store.load_account().as_ref(), Some(&account));
        assert_eq!(store.load_api_key().as_deref(), Some("secret-key-123"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.path().join("nexus_auth.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        store.clear().unwrap();
        assert!(store.load_account().is_none());
        assert!(store.load_api_key().is_none());
    }

    #[test]
    fn resolves_exact_game_domain_from_graphql_lookup() {
        assert_eq!(clean_game_title_for_nexus("Stellar Blade™"), "Stellar Blade");
        let raw = r#"{
          "data": {
            "games": {
              "nodes": [
                { "id": 7800, "domainName": "eldenringnightreign", "name": "Elden Ring Nightreign" },
                { "id": 4333, "domainName": "eldenring", "name": "Elden Ring" }
              ]
            }
          }
        }"#;
        assert_eq!(
            parse_games_lookup_response(raw, "Elden Ring™").unwrap().as_deref(),
            Some("eldenring")
        );
    }

    #[test]
    fn formats_and_compares_nexus_versions_cleanly() {
        assert_eq!(format_nexus_version("2.2"), "v2.2");
        assert_eq!(format_nexus_version("v2"), "v2");
        assert_eq!(format_nexus_version("V1.0.3"), "V1.0.3");
        assert_eq!(format_nexus_version("  "), "");

        assert!(is_version_newer(Some("1.0"), "1.1"));
        assert!(is_version_newer(Some("v2.2"), "2.10"));
        assert!(!is_version_newer(Some("v2.2"), "2.2"));
        assert!(!is_version_newer(Some("2.3"), "2.2"));
        assert!(!is_version_newer(None, "1.0"));
    }

    #[test]
    fn parses_enriched_legacy_detail_gallery_requirements_and_dates() {
        let raw = r#"{
          "data": {
            "legacyMods": {
              "nodes": [{
                "modId": 1496,
                "gameId": 7804,
                "name": "Hackclaw-Dashweier",
                "version": "1.0.0",
                "author": "BilibiliMT",
                "summary": "Outfit mod",
                "description": "[img]https://cdn.example.com/a.jpg[/img][img]https://cdn.example.com/b.png[/img][b]Info[/b]",
                "pictureUrl": "https://cdn.example.com/cover.jpg",
                "createdAt": "2026-11-25T12:50:00Z",
                "updatedAt": "2026-11-25T12:50:00Z",
                "tags": [{ "name": "Outfits" }, { "name": "  " }, { "name": "EVE" }],
                "uploader": { "name": "BilibiliMT" },
                "modCategory": { "name": "Outfits" },
                "downloads": 332,
                "endorsements": 0,
                "modRequirements": {
                  "nexusRequirements": {
                    "nodes": [{
                      "modId": "1496",
                      "modName": "CNS",
                      "url": "https://www.nexusmods.com/stellarblade/mods/1496",
                      "notes": "Required",
                      "externalRequirement": false
                    }]
                  }
                }
              }]
            },
            "modFiles": [{
              "fileId": 6859,
              "name": "Main",
              "version": "1.0.0",
              "category": "MAIN",
              "size": 1024,
              "uri": "main.zip",
              "primary": 1,
              "date": 1752883399,
              "scannedV2": "VERIFIED",
              "totalDownloads": 332,
              "uniqueDownloads": 296,
              "changelogText": ["Added CNS", "Fixed bug"]
            }, {
              "fileId": 6860,
              "name": "Optional",
              "version": null,
              "category": "OPTIONAL",
              "size": 10,
              "uri": "opt.zip",
              "primary": 0,
              "scannedV2": "VERIFIED",
              "changelogText": []
            }]
          }
        }"#;

        let detail = parse_mod_detail_response(raw, "stellarblade").unwrap();
        assert_eq!(detail.files.len(), 2);
        assert_eq!(detail.files[0].changelog.as_deref(), Some("Added CNS\nFixed bug"));
        assert_eq!(detail.files[1].changelog, None);
        assert_eq!(detail.files[1].version, "");
        assert_eq!(detail.uploader_name.as_deref(), Some("BilibiliMT"));
        assert_eq!(detail.unique_downloads, 296);
        assert_eq!(detail.virus_status.as_deref(), Some("VERIFIED"));
        assert_eq!(
            detail.gallery_urls,
            vec![
                "https://cdn.example.com/cover.jpg",
                "https://cdn.example.com/a.jpg",
                "https://cdn.example.com/b.png"
            ]
        );
        assert_eq!(detail.requirements.len(), 1);
        assert_eq!(detail.requirements[0].mod_id, Some(1496));
        assert_eq!(detail.tags, vec!["Outfits", "EVE"]);
        assert_eq!(
            format_nexus_iso_date(detail.created_at.as_deref().unwrap()),
            "25 nov 2026"
        );
        assert_eq!(format_unix_date(1752883399), "19 jul 2025");

        let clean = sanitize_bbcode_to_text(
            "See [url=https://www.nexusmods.com/stellarblade/mods/46]EVE2Tachy[/url] at &#92;SB&#92;Content",
        );
        assert_eq!(
            clean,
            "See EVE2Tachy (https://www.nexusmods.com/stellarblade/mods/46) at \\SB\\Content"
        );

        let logs = parse_changelogs_response(
            r#"{"1.0.0":["Initial"],"1.2.0":["Fixed [b]bug[/b]","Added hair"]}"#,
        );
        assert_eq!(logs.len(), 2);
        assert_eq!(logs[0].0, "1.2.0");
        assert_eq!(logs[0].1, vec!["Fixed bug", "Added hair"]);
    }

    #[test]
    fn gallery_extraction_skips_donation_and_branding_images() {
        let description = concat!(
            "[url=https://ko-fi.com/bourbibouze][img]https://global.discourse-cdn.com/mcneel/uploads/53f9.png[/img][/url]\n",
            "[img]https://cdn.example.com/shot1.jpg[/img]\n",
            "<a href=\"https://www.patreon.com/author\"><img src=\"https://cdn.example.com/support.png\"></a>\n",
            "[img]https://cdn.example.com/logo.png[/img]\n",
            "[img]https://cdn.example.com/shot2.png[/img]\n",
            "[url=https://www.nexusmods.com/stellarblade/mods/46][img]https://cdn.example.com/shot3.jpg[/img][/url]"
        );
        let urls = extract_gallery_urls(
            Some("https://cdn.example.com/cover.jpg"),
            None,
            description,
        );
        assert_eq!(
            urls,
            vec![
                "https://cdn.example.com/cover.jpg",
                "https://cdn.example.com/shot1.jpg",
                "https://cdn.example.com/shot2.png",
                "https://cdn.example.com/shot3.jpg"
            ]
        );
    }

    #[test]
    fn nexus_game_candidates_roman_numerals_and_domain_sanitizer_work() {
        let candidates = nexus_game_search_candidates("DARK SOULS™ II: Scholar of the First Sin");
        assert!(candidates.iter().any(|c| c == "DARK SOULS II: Scholar of the First Sin"));
        assert!(candidates.iter().any(|c| c == "DARK SOULS II"));
        assert!(candidates.iter().any(|c| c == "DARK SOULS 2"));

        assert_eq!(
            sanitize_nexus_domain_input("https://www.nexusmods.com/darksouls2/mods/123"),
            Some("darksouls2".to_string())
        );
        assert_eq!(
            sanitize_nexus_domain_input("  DarkSouls2  "),
            Some("darksouls2".to_string())
        );
        assert_eq!(
            sanitize_nexus_domain_input("https://example.com/darksouls2"),
            None
        );

        let gql = r#"{"data":{"games":{"nodes":[{"id":482,"domainName":"darksouls2","name":"Dark Souls 2"}]}}}"#;
        let matched = parse_games_lookup_response(gql, "DARK SOULS II").unwrap();
        assert_eq!(matched.as_deref(), Some("darksouls2"));
    }

    #[test]
    fn builds_full_graphql_filter_and_handles_short_wildcards_and_bounds() {
        let query = NexusBrowseQuery {
            game_domain: "nierautomata".to_string(),
            search: Some(" 2B ".to_string()),
            sort: NexusSort::Downloads,
            sort_direction: NexusSortDirection::Desc,
            filters: NexusBrowseFilters {
                category: Some("Characters".to_string()),
                language: Some("English".to_string()),
                include_tags: vec!["Textures".to_string()],
                exclude_tags: vec!["Sexualised".to_string()],
                author: Some("A".to_string()),
                uploader: Some("Petrarca22".to_string()),
                description: Some("hd texture".to_string()),
                mod_id: Some(30),
                adult: NexusAdultFilter::OnlyAdult,
                has_updated: Some(true),
                supports_vortex: Some(false),
                direct_download_enabled: Some(true),
                min_downloads: Some(100),
                max_downloads: Some(u64::MAX),
                min_endorsements: Some(10),
                max_endorsements: None,
                min_file_size_kb: Some(512),
                max_file_size_kb: Some(4096),
                created_within: NexusTimeRange::Last30Days,
                updated_within: NexusTimeRange::Last7Days,
            },
            offset: 0,
            count: 24,
        };

        let now_unix = 1_700_000_000;
        let built = build_browse_mods_filter_json(&query, now_unix);
        let obj = built.as_object().unwrap();

        assert_eq!(
            obj["gameDomainName"],
            json!([{ "value": "nierautomata", "op": "EQUALS" }])
        );
        assert_eq!(obj["name"], json!([{ "value": "2B", "op": "WILDCARD" }]));
        assert_eq!(obj["author"], json!([{ "value": "A", "op": "EQUALS" }]));
        assert_eq!(
            obj["uploader"],
            json!([{ "value": "Petrarca22", "op": "WILDCARD" }])
        );
        assert_eq!(
            obj["description"],
            json!([{ "value": "hd texture", "op": "MATCHES" }])
        );
        assert_eq!(obj["modId"], json!([{ "value": "30", "op": "EQUALS" }]));
        assert_eq!(
            obj["categoryName"],
            json!([{ "value": "Characters", "op": "EQUALS" }])
        );
        assert_eq!(
            obj["languageName"],
            json!([{ "value": "English", "op": "EQUALS" }])
        );
        assert_eq!(
            obj["tag"],
            json!([
                { "value": "Textures", "op": "EQUALS" },
                { "value": "Sexualised", "op": "NOT_EQUALS" }
            ])
        );
        assert_eq!(
            obj["adultContent"],
            json!([{ "value": true, "op": "EQUALS" }])
        );
        assert_eq!(
            obj["hasUpdated"],
            json!([{ "value": true, "op": "EQUALS" }])
        );
        assert_eq!(
            obj["supportsVortex"],
            json!([{ "value": false, "op": "EQUALS" }])
        );
        assert_eq!(
            obj["directDownloadEnabled"],
            json!([{ "value": true, "op": "EQUALS" }])
        );
        assert_eq!(
            obj["downloads"],
            json!([
                { "value": 100, "op": "GTE" },
                { "value": i32::MAX as u64, "op": "LTE" }
            ])
        );
        assert_eq!(
            obj["endorsements"],
            json!([{ "value": 10, "op": "GTE" }])
        );
        assert_eq!(
            obj["fileSize"],
            json!([
                { "value": 512, "op": "GTE" },
                { "value": 4096, "op": "LTE" }
            ])
        );
        assert_eq!(
            obj["createdAt"],
            json!([{ "value": (now_unix - 30 * 86_400).to_string(), "op": "GTE" }])
        );
        assert_eq!(
            obj["updatedAt"],
            json!([{ "value": (now_unix - 7 * 86_400).to_string(), "op": "GTE" }])
        );

        let default_query = NexusBrowseQuery {
            game_domain: "nierautomata".to_string(),
            search: None,
            sort: NexusSort::Endorsements,
            sort_direction: NexusSortDirection::Desc,
            filters: NexusBrowseFilters::default(),
            offset: 0,
            count: 24,
        };
        let default_built = build_browse_mods_filter_json(&default_query, now_unix);
        assert_eq!(
            default_built,
            json!({
                "gameDomainName": [{ "value": "nierautomata", "op": "EQUALS" }],
                "adultContent": [{ "value": false, "op": "EQUALS" }]
            })
        );
    }

    #[test]
    fn builds_all_graphql_sort_variants_and_parses_facets() {
        for sort in NexusSort::all() {
            let desc = sort.as_graphql_sort(NexusSortDirection::Desc);
            let asc = sort.as_graphql_sort(NexusSortDirection::Asc);
            if *sort == NexusSort::Random {
                assert_eq!(desc, json!([{ "random": {} }]));
                assert_eq!(asc, json!([{ "random": {} }]));
            } else {
                let arr = desc.as_array().unwrap();
                let obj = arr[0].as_object().unwrap();
                let inner = obj.values().next().unwrap();
                assert_eq!(inner["direction"], "DESC");
                let arr_asc = asc.as_array().unwrap();
                let inner_asc = arr_asc[0].as_object().unwrap().values().next().unwrap();
                assert_eq!(inner_asc["direction"], "ASC");
            }
        }

        let raw_facets = r#"{
          "data": {
            "mods": {
              "facetsData": {
                "categoryName": { "Weapons": 10, "Characters": 30, "Empty": 0 },
                "tag": { "Replacer": 5, "Textures": 20, "Alpha": 20 },
                "languageName": { "Spanish": 4, "English": 100 }
              }
            }
          }
        }"#;
        let facets = parse_game_facets_response(raw_facets).unwrap();
        assert_eq!(
            facets.categories,
            vec![
                NexusFacetItem { name: "Characters".to_string(), count: 30 },
                NexusFacetItem { name: "Weapons".to_string(), count: 10 },
            ]
        );
        assert_eq!(
            facets.tags,
            vec![
                NexusFacetItem { name: "Alpha".to_string(), count: 20 },
                NexusFacetItem { name: "Textures".to_string(), count: 20 },
                NexusFacetItem { name: "Replacer".to_string(), count: 5 },
            ]
        );
        assert_eq!(
            facets.languages,
            vec![
                NexusFacetItem { name: "English".to_string(), count: 100 },
                NexusFacetItem { name: "Spanish".to_string(), count: 4 },
            ]
        );
    }
}
