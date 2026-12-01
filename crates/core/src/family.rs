//! Family mode and requests.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A person's family rules (kids), quota and approving rights (anyone).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FamilyRules {
    pub user_id: i64,
    /// Titles rated up to this age play without asking (None: only approved ones).
    pub max_age: Option<i64>,
    pub allow_unrated: bool,
    pub allowed_genres: Vec<String>,
    pub blocked_genres: Vec<String>,
    /// Also allowed: what's approved for this (older) sibling.
    pub inherit_from: Option<i64>,
    /// Not-allowed titles show locked with a Request button (else hidden).
    pub show_locked: bool,
    /// "weekday" / "weekend" → ["07:00", "20:00"]; missing = any time.
    pub hours: BTreeMap<String, Vec<String>>,
    pub weekly_requests: Option<i64>,
    pub auto_approve: bool,
    pub can_approve: bool,
}

/// A title a parent allowed (for one kid, or every kid when user_id is None).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grant {
    pub id: i64,
    pub user_id: Option<i64>,
    pub title_id: i64,
    pub title: String,
    pub poster: Option<String>,
    pub season: Option<i64>,
    pub until: Option<String>,
    pub granted_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GrantRequest {
    pub user_id: Option<i64>,
    pub title_id: i64,
    pub season: Option<i64>,
    /// Time-limited (hours).
    pub hours: Option<i64>,
}

/// One viewing session, for the parent's activity page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayRecord {
    pub title_id: Option<i64>,
    pub title: String,
    pub poster: Option<String>,
    pub episode: Option<String>,
    pub device: String,
    pub started_at: String,
    pub last_seen: String,
    pub position: f64,
}

/// A request to watch (kids) or to get (anyone) a title.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaRequest {
    pub id: i64,
    pub user_id: i64,
    pub user_name: String,
    pub user_avatar: String,
    pub title_id: Option<i64>,
    pub kind: String,
    pub name: String,
    pub year: Option<i64>,
    pub poster: Option<String>,
    pub overview: String,
    pub certification: String,
    pub seasons: Vec<i64>,
    pub note: String,
    /// pending, approved, denied, available, failed
    pub status: String,
    pub follow: bool,
    pub reason: String,
    pub decided_by_name: Option<String>,
    pub decided_at: Option<String>,
    pub created_at: String,
    /// The requester is a kid (so approving also allows watching).
    pub for_kid: bool,
}

/// Something to request: a title in the catalog, or one the lookup found.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewRequest {
    pub title_id: Option<i64>,
    pub kind: String,
    pub tmdb_id: Option<i64>,
    pub tvdb_id: Option<i64>,
    pub imdb_id: Option<String>,
    pub name: String,
    pub year: Option<i64>,
    pub poster: Option<String>,
    pub overview: String,
    pub certification: String,
    pub seasons: Vec<i64>,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Decision {
    /// Also download it.
    pub follow: bool,
    /// Allow it for this many hours only.
    pub hours: Option<i64>,
    pub reason: String,
}

/// A lookup result (title not necessarily in the catalog).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookupResult {
    pub kind: String,
    pub name: String,
    pub year: Option<i64>,
    pub overview: String,
    pub poster: Option<String>,
    pub certification: String,
    pub tmdb_id: Option<i64>,
    pub tvdb_id: Option<i64>,
    pub imdb_id: Option<String>,
    pub seasons: Vec<i64>,
    /// Already in the catalog under this id.
    pub title_id: Option<i64>,
    /// For kids: they may already watch it.
    pub allowed: bool,
    /// Already asked and waiting.
    pub pending: bool,
}
