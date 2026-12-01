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
    /// Needs a sign-in Matinee can't do yet.
    pub needs_login: bool,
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
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourcesReply {
    pub sources: Vec<Source>,
    /// Indexers that failed this time, with why.
    pub errors: Vec<(String, String)>,
    pub searched: Vec<String>,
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
