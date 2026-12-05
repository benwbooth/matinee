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
    /// Their own limits (None = the global default).
    pub movie_limit: Option<i64>,
    pub season_limit: Option<i64>,
    pub quota_days: Option<i64>,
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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayRecord {
    /// The play's own id (to remove it from your history).
    pub id: i64,
    pub title_id: Option<i64>,
    pub episode_id: Option<i64>,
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

/// Something from Discover (or search), with how it stands here.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoverItem {
    pub kind: String,
    pub name: String,
    pub year: Option<i64>,
    pub overview: String,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub rating: Option<f64>,
    pub genres: Vec<String>,
    pub tmdb_id: Option<i64>,
    pub tvdb_id: Option<i64>,
    pub imdb_id: Option<String>,
    /// In the library under this id.
    pub title_id: Option<i64>,
    /// available, partial, pending, requested, blocked, or "".
    pub status: String,
    /// Kids: may already watch it.
    pub allowed: bool,
    pub on_watchlist: bool,
    /// Movies: out on digital or disc somewhere (TMDB release types 4/5).
    pub on_video: bool,
    /// When it first came out on digital or disc, if known (YYYY-MM-DD).
    pub video_date: Option<String>,
    /// First release (movies) or first air date (shows), if known (YYYY-MM-DD).
    pub release_date: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DiscoverRow {
    pub key: String,
    pub title: String,
    pub items: Vec<DiscoverItem>,
}

/// A watchlist or blocklist entry.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListEntry {
    pub id: i64,
    pub kind: String,
    pub title_id: Option<i64>,
    pub tmdb_id: Option<i64>,
    pub tvdb_id: Option<i64>,
    pub imdb_id: Option<String>,
    pub name: String,
    pub year: Option<i64>,
    pub poster: Option<String>,
    pub reason: String,
    pub added_by: Option<String>,
    pub added_at: String,
}

/// A reported problem with a title.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Issue {
    pub id: i64,
    pub title_id: i64,
    pub title: String,
    pub poster: Option<String>,
    pub episode_id: Option<i64>,
    pub episode: Option<String>,
    pub season: Option<i64>,
    /// video, audio, subtitles, other
    pub kind: String,
    /// open, resolved
    pub status: String,
    pub created_by: i64,
    pub created_by_name: String,
    pub created_at: String,
    pub updated_at: String,
    pub comments: Vec<IssueComment>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IssueComment {
    pub id: i64,
    pub user_name: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewIssue {
    pub title_id: i64,
    pub episode_id: Option<i64>,
    pub season: Option<i64>,
    pub kind: String,
    pub description: String,
}

/// How much someone has left to request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Quota {
    pub days: i64,
    pub movies_used: i64,
    pub movie_limit: Option<i64>,
    pub seasons_used: i64,
    pub season_limit: Option<i64>,
    /// The owner (and people with no limits) aren't counted.
    pub unlimited: bool,
}

/// Counts for the sidebar badges.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Badges {
    pub pending_requests: i64,
    pub open_issues: i64,
}

/// Which events someone gets notified about.
pub const NOTIFY_EVENTS: &[(&str, &str)] = &[
    ("request_pending", "Someone asks for something (approvers)"),
    ("request_approved", "Your request was approved"),
    ("request_denied", "Your request was turned down"),
    ("request_available", "Something you asked for is ready"),
    ("request_failed", "A download couldn't start (approvers)"),
    ("issue_created", "Someone reported a problem (approvers)"),
    ("issue_comment", "A reply on a problem report"),
    ("issue_resolved", "A problem you reported was fixed"),
    ("health", "Something on the server stopped (or started) working (owner)"),
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NotifyPrefs {
    pub events: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PushDevice {
    pub id: i64,
    pub label: String,
    pub created_at: String,
}
