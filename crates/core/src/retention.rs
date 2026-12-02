//! Clean-up: which watched files go, which never do, and why (phase 8).

use serde::{Deserialize, Serialize};

/// One library file the clean-up looked at.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupFile {
    pub file_id: i64,
    pub title_id: i64,
    /// movie, series or sports
    pub kind: String,
    pub title: String,
    /// "S02E05", "Main Card", or empty for a movie.
    pub label: String,
    pub path: String,
    pub size: i64,
    pub watched: bool,
    pub last_played: Option<String>,
    pub added_at: String,
    /// Goes in the normal (watched) clean-up.
    pub eligible: bool,
    /// Why it stays, in plain words; empty when it goes.
    pub reasons: Vec<String>,
    /// Its place in the low-space order (TV and sports only; None = never).
    pub emergency_rank: Option<i64>,
}

/// A file the clean-up deletes (or would, in a practice run).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupItem {
    pub file_id: i64,
    pub title_id: i64,
    pub kind: String,
    pub title: String,
    pub label: String,
    pub path: String,
    pub size: i64,
    pub watched: bool,
    /// retention (watched), league (sports "delete after"), or emergency (low space)
    pub policy: String,
    pub reason: String,
}

/// The last clean-up pass, for the Clean-up page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupReport {
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub ok: bool,
    pub error: Option<String>,
    /// Practice run: nothing was deleted.
    pub dry_run: bool,
    pub free_bytes: i64,
    pub total_bytes: i64,
    pub min_free_percent: i64,
    /// Free space once the queue is through (estimate).
    pub free_after: i64,
    /// Below the floor even after deleting everything allowed.
    pub short: bool,
    pub queue: Vec<CleanupItem>,
    pub files: Vec<CleanupFile>,
    pub deleted: i64,
    pub freed: i64,
    pub torrents_removed: i64,
}

/// A file in the recycle bin.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecycledFile {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub title_id: Option<i64>,
    pub title: String,
    pub reason: String,
    pub deleted_at: String,
    pub purge_at: String,
}

/// A recent clean-up action (from the history log).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupAction {
    pub at: String,
    pub kind: String,
    pub message: String,
}

/// Everything the Clean-up page shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupStatus {
    pub report: Option<CleanupReport>,
    pub running: bool,
    pub recycle: Vec<RecycledFile>,
    pub actions: Vec<CleanupAction>,
}
