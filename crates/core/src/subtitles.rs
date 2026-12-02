//! Subtitles for files on the drive (phase 9).

use serde::{Deserialize, Serialize};

/// A subtitle a video has: a file next to it, or a track inside it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleHave {
    /// The saved file's id (None for a track inside the video).
    pub id: Option<i64>,
    /// Track number inside the video (for extracting).
    pub track: Option<i64>,
    pub language: String,
    pub hi: bool,
    pub forced: bool,
    pub embedded: bool,
    /// A picture subtitle (Blu-ray PGS): not every player shows it.
    pub image: bool,
    /// disk, a provider, extracted
    pub provider: String,
    pub score: Option<i64>,
    pub synced: bool,
    pub manual: bool,
    pub path: String,
}

/// One video's subtitles.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileSubtitles {
    pub file_id: i64,
    pub label: String,
    pub path: String,
    pub have: Vec<SubtitleHave>,
    /// "eng", or "eng (forced)".
    pub missing: Vec<String>,
}

/// A subtitle a provider offers (manual search).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleOffer {
    pub key: String,
    pub provider: String,
    pub language: String,
    pub release: String,
    pub hi: bool,
    pub forced: bool,
    pub hash: bool,
    pub score: i64,
    pub matches: Vec<String>,
    pub uploader: String,
    /// Below the minimum score: wouldn't be picked automatically.
    pub below_minimum: bool,
}

/// A video missing subtitles (Wanted › Subtitles).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleWanted {
    pub file_id: i64,
    pub title_id: i64,
    pub kind: String,
    pub title: String,
    pub label: String,
    pub missing: Vec<String>,
    pub attempts: i64,
    pub last_searched: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleBlacklisted {
    pub id: i64,
    pub provider: String,
    pub provider_id: String,
    pub language: String,
    pub reason: String,
    pub at: String,
    pub title: String,
}
