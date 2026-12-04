//! Indexers and the releases they find.

use serde::{Deserialize, Serialize};

/// A configured indexer, as the owner sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexerInfo {
    pub id: i64,
    pub definition: String,
    pub name: String,
    pub description: String,
    pub site: String,
    pub enabled: bool,
    pub priority: i64,
    /// Setting values (secrets come back empty).
    pub settings: Vec<(String, String)>,
    pub last_ok: Option<String>,
    pub last_error: Option<String>,
    /// Backing off after failures until this time.
    pub disabled_until: Option<String>,
    /// The definition file is missing (removed upstream).
    pub missing: bool,
    /// public / semi-private / private
    pub kind: String,
    pub language: String,
    /// The site's addresses (first is the default) and old ones it moved from.
    pub links: Vec<String>,
    /// Top-level Newznab categories it has (2000 movies, 5000 TV, ...).
    pub categories: Vec<u32>,
    pub options: IndexerOptions,
    /// Matinee signed in to the site at this time (sites with a sign-in).
    pub signed_in_at: Option<String>,
    pub has_login: bool,
    pub failing_since: Option<String>,
    /// The Torznab feed address other apps can use.
    pub feed_url: String,
}

/// Per-indexer switches, limits and seeding goals (Prowlarr's per-indexer
/// settings and sync profiles).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexerOptions {
    /// Checked for new releases every few minutes.
    pub rss: bool,
    /// Used when Matinee (or Sonarr/Radarr) searches by itself.
    pub auto_search: bool,
    /// Used when someone searches (Stream now, the Search page).
    pub interactive: bool,
    pub min_seeders: i64,
    pub seed_ratio: Option<f64>,
    /// Minutes.
    pub seed_time: Option<i64>,
    pub pack_seed_time: Option<i64>,
    pub query_limit: Option<i64>,
    pub grab_limit: Option<i64>,
    /// "day" or "hour"
    pub limit_unit: String,
    /// When a site has both, take the magnet rather than the .torrent.
    pub prefer_magnet: bool,
    pub tags: Vec<String>,
    /// Log each request and reply (secrets hidden) to System › Logs.
    pub debug: bool,
}

impl Default for IndexerOptions {
    fn default() -> Self {
        IndexerOptions {
            rss: true,
            auto_search: true,
            interactive: true,
            min_seeders: 1,
            seed_ratio: None,
            seed_time: None,
            pack_seed_time: None,
            query_limit: None,
            grab_limit: None,
            limit_unit: "day".into(),
            prefer_magnet: true,
            tags: Vec::new(),
            debug: false,
        }
    }
}

/// One indexer's numbers over a period.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexerStats {
    pub indexer_id: i64,
    pub name: String,
    pub queries: i64,
    pub failed: i64,
    pub rss: i64,
    pub grabs: i64,
    pub failed_grabs: i64,
    pub avg_ms: i64,
    pub results: i64,
    /// Queries per source (stream, manual, sonarr, radarr, ...).
    pub by_source: Vec<(String, i64)>,
}

/// One logged query, grab, test or sign-in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueryLog {
    pub id: i64,
    pub at: String,
    pub indexer_id: i64,
    pub indexer: String,
    pub kind: String,
    pub source: String,
    pub query: String,
    /// JSON of what was sent.
    pub params: String,
    pub results: i64,
    pub ms: i64,
    pub error: Option<String>,
    pub title: Option<String>,
}

/// What Switch over did (or would do) in one app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArrSwitch {
    pub app: String,
    pub changed: Vec<String>,
    pub added: Vec<String>,
    pub left: Vec<String>,
    pub error: Option<String>,
}

/// A definition in the catalog (Prowlarr's files).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefinitionInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub language: String,
    /// public / semi-private / private
    pub kind: String,
    pub links: Vec<String>,
    pub settings: Vec<SettingInfo>,
    /// Signs in with a picture puzzle (captcha) Matinee can't solve: paste a cookie instead.
    pub needs_login: bool,
    /// Signs in with a user name and password, which Matinee does itself.
    pub has_login: bool,
    pub legacylinks: Vec<String>,
    /// Top-level Newznab categories (2000 movies, 5000 TV, ...).
    pub categories: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingInfo {
    pub name: String,
    pub label: String,
    /// text, password, checkbox, select, info
    pub kind: String,
    pub default: String,
    pub options: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexerSave {
    pub definition: String,
    pub name: String,
    pub enabled: bool,
    pub priority: i64,
    pub settings: Vec<(String, String)>,
    /// None leaves them as they are (the on/off switch sends none).
    #[serde(default)]
    pub options: Option<IndexerOptions>,
}

/// A release that can be streamed or downloaded.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub title: String,
    pub indexer: String,
    pub indexer_id: i64,
    pub size: u64,
    pub seeders: Option<i64>,
    pub leechers: Option<i64>,
    pub date: Option<String>,
    pub magnet: Option<String>,
    pub download: Option<String>,
    pub details: Option<String>,
    pub infohash: Option<String>,
    /// Premiumize has it: streams instantly.
    pub cached: bool,
    pub resolution: u32,
    /// "WEB-DL", "BluRay", "Remux", ...
    pub source: String,
    pub codec: String,
    pub hdr: Vec<String>,
    pub audio: String,
    pub languages: Vec<String>,
    /// A whole season (or several) rather than this one episode.
    pub pack: bool,
    pub group: String,
    /// Higher is better; the list comes sorted by it.
    pub score: i64,
    /// Newznab categories the site gave it.
    pub categories: Vec<u32>,
    /// What Matinee's rules make of it for this title (quality, score,
    /// formats, why it would be rejected), as an automatic grab judges it.
    #[serde(default)]
    pub verdict: Option<crate::ReleaseDecision>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourcesReply {
    pub sources: Vec<Source>,
    /// Indexers that failed this time, with why.
    pub errors: Vec<(String, String)>,
    pub searched: Vec<String>,
    /// Every indexer has answered (false: more may come; ask again).
    pub done: bool,
    /// Releases over this device's size limit, left out (`all=true` shows them).
    pub hidden: usize,
    /// The size limit used, in GB (none: everything shown).
    pub max_gb: Option<f64>,
}

/// What to stream instead of a file on the drive.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceRef {
    pub title: String,
    pub magnet: Option<String>,
    pub download: Option<String>,
    pub infohash: Option<String>,
    pub indexer_id: i64,
}
