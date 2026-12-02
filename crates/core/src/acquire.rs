//! Acquisition: qualities, custom formats, quality profiles, release rules,
//! and the decision the engine makes about one release.

use serde::{Deserialize, Serialize};

/// One quality (source × resolution), with its size limits in MB per minute
/// of running time (multiplied by the episodes a release covers).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QualityDef {
    /// "WEBDL-1080p", "Bluray-2160p", "Remux-2160p", "CAM" ...
    pub name: String,
    pub title: String,
    /// web, webrip, bluray, remux, tv, dvd, cam, telesync, telecine, workprint, screener, regional, brdisk, rawhd, unknown
    pub source: String,
    pub resolution: u32,
    pub min_mb_min: f64,
    pub preferred_mb_min: Option<f64>,
    pub max_mb_min: Option<f64>,
    /// Built-in order, lowest first (used for new profiles).
    pub rank: i64,
}

/// One condition of a custom format.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatCondition {
    pub name: String,
    /// title, group, language, source, resolution, modifier, size, release_type,
    /// flag, cached, library, kind
    pub kind: String,
    /// A regex (title, group), a language, source, resolution ("2160"),
    /// modifier, release type (single, multi, pack), flag, or kind (movie, series).
    pub value: String,
    /// Size in GB (kind = size).
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub negate: bool,
    pub required: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomFormat {
    pub id: i64,
    pub name: String,
    pub include_in_rename: bool,
    pub conditions: Vec<FormatCondition>,
}

/// A rung of a profile: one quality, or a group of equal ones.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileItem {
    pub name: String,
    pub qualities: Vec<String>,
    pub allowed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QualityProfile {
    pub id: i64,
    pub name: String,
    /// series, movie or any: which titles it's offered for.
    pub kind: String,
    pub upgrade_allowed: bool,
    /// The item (quality or group name) upgrades stop at.
    pub cutoff: String,
    pub min_format_score: i64,
    pub cutoff_format_score: i64,
    pub min_upgrade_format_score: i64,
    /// Lowest first.
    pub items: Vec<ProfileItem>,
    /// (custom format id, score)
    pub scores: Vec<(i64, i64)>,
}

/// Must contain / must not contain (Sonarr's release profiles).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReleaseProfile {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
    /// Terms, or /regex/.
    pub required: Vec<String>,
    pub ignored: Vec<String>,
    /// Only titles with one of these tags (empty: all).
    pub tags: Vec<String>,
}

/// Everything the Quality tab edits, in one go.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QualitySetup {
    pub qualities: Vec<QualityDef>,
    pub formats: Vec<CustomFormat>,
    pub profiles: Vec<QualityProfile>,
    pub release_profiles: Vec<ReleaseProfile>,
}

/// "Try a release" on the Quality tab (and the engine's input).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TryRelease {
    pub title: String,
    pub size: u64,
    /// series or movie
    pub kind: String,
    /// Minutes per episode (or the movie).
    pub runtime: Option<i64>,
    pub cached: bool,
    pub in_library: bool,
    pub profile_id: Option<i64>,
    pub flags: Vec<String>,
}

/// What the engine makes of one release.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReleaseDecision {
    pub quality: String,
    pub resolution: u32,
    pub source: String,
    pub languages: Vec<String>,
    pub group: String,
    /// single, multi or pack
    pub release_type: String,
    pub formats: Vec<String>,
    pub score: i64,
    /// Place of its quality in the profile (higher is better; -1 not allowed).
    pub rank: i64,
    pub rejections: Vec<String>,
    pub accepted: bool,
    /// Meets the profile's cutoff (no upgrade wanted after it).
    pub meets_cutoff: bool,
}

/// A show or movie from the metadata services (Sonarr's Skyhook / Radarr's).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetaTitle {
    /// series or movie
    pub kind: String,
    pub tvdb_id: Option<i64>,
    pub tmdb_id: Option<i64>,
    pub imdb_id: Option<String>,
    pub title: String,
    pub year: Option<i64>,
    pub overview: String,
    pub status: String,
    pub runtime: Option<i64>,
    pub network: String,
    pub genres: Vec<String>,
    pub certification: String,
    pub original_language: String,
    pub poster: Option<String>,
    pub fanart: Option<String>,
    pub first_aired: Option<String>,
    pub in_cinemas: Option<String>,
    pub digital_release: Option<String>,
    pub physical_release: Option<String>,
    pub alternative_titles: Vec<String>,
    /// Shows: season numbers (0 = specials).
    pub seasons: Vec<i64>,
    /// Shows: standard, daily or anime (a guess for new shows).
    pub series_type: String,
    pub last_aired: Option<String>,
    /// Already in Matinee's library.
    pub title_id: Option<i64>,
    pub episodes: Vec<MetaEpisode>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetaEpisode {
    pub tvdb_id: Option<i64>,
    pub season: i64,
    pub number: i64,
    pub absolute: Option<i64>,
    pub title: String,
    pub overview: String,
    pub air_date: Option<String>,
    pub air_date_utc: Option<String>,
    pub runtime: Option<i64>,
}

/// Something Matinee wants: a missing episode or movie, or a file below the cutoff.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WantedItem {
    pub title_id: i64,
    pub episode_id: Option<i64>,
    /// series, movie or sports
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    pub poster: Option<String>,
    pub season: Option<i64>,
    pub number: Option<i64>,
    pub episode_title: String,
    pub air_date: Option<String>,
    /// missing or upgrade
    pub reason: String,
    /// The file on disk now (upgrades).
    pub file_quality: Option<String>,
    pub last_search: Option<String>,
    /// A movie that isn't released yet: listed, not searched.
    pub not_out_yet: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WantedReply {
    pub items: Vec<WantedItem>,
    pub missing: i64,
    pub upgrades: i64,
}

/// One row of the shadow comparison: Matinee's pick next to the app's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShadowDecision {
    pub id: i64,
    pub at: String,
    pub title_id: i64,
    pub title: String,
    pub poster: Option<String>,
    /// "S02E03", "S02" (pack) or "" (movie)
    pub what: String,
    pub via: String,
    pub action: String,
    pub reason: String,
    pub release_title: String,
    pub indexer: String,
    pub quality: String,
    pub score: i64,
    pub cached: bool,
    pub size: u64,
    pub candidates: i64,
    pub arr_title: Option<String>,
    pub arr_quality: Option<String>,
    pub arr_score: Option<i64>,
    pub arr_at: Option<String>,
    /// same, better, worse, equal, matinee_only, arr_only
    pub verdict: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShadowSummary {
    /// (verdict, count) over the period.
    pub verdicts: Vec<(String, i64)>,
    /// Grabs the app made that Matinee didn't pick anything for.
    pub arr_only: i64,
    pub modes: Vec<(String, String)>,
    pub last_rss: Option<String>,
}

/// How many library files Matinee's naming would name exactly as they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamingCheck {
    pub total: i64,
    pub same: i64,
    /// (as it is, as Matinee would name it), without extensions.
    pub differences: Vec<(String, String)>,
}

/// One of Matinee's own downloads, grab to library.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueueItem {
    pub id: i64,
    pub title_id: i64,
    pub title: String,
    pub poster: Option<String>,
    pub what: String,
    pub release_title: String,
    pub quality: String,
    /// premiumize or qbittorrent
    pub route: String,
    /// downloading, importing, imported, failed
    pub state: String,
    pub progress: f64,
    pub message: Option<String>,
    pub added_at: String,
    pub updated_at: String,
}

/// A release Matinee won't take again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlocklistEntry {
    pub id: i64,
    pub title: String,
    pub release_title: String,
    pub reason: String,
    pub at: String,
}

/// A title's acquisition settings (title page, owner).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleAcquire {
    pub monitored: bool,
    pub profile_id: Option<i64>,
    /// Movies: announced, inCinemas or released.
    pub min_availability: String,
    /// Matinee downloads this kind itself (after the cutover).
    pub managed: bool,
    /// off, shadow or matinee
    pub mode: String,
    /// Shows: whether new seasons get monitored (all or none).
    pub monitor_new: String,
    /// Shows: standard, daily or anime.
    pub series_type: String,
    /// Shows: each season and how much of it is monitored.
    pub seasons: Vec<SeasonMonitor>,
    /// Sports: card parts to download ("Prelims,Main Card"; empty = whole event).
    pub monitored_parts: String,
    /// Sports: event types followed ("PPV,FightNight").
    pub event_types: String,
    /// Never cleaned up, not even when space runs low.
    pub keep: bool,
    /// Sports: delete event files this many days after the event (0 = only once watched).
    pub delete_after_days: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeasonMonitor {
    pub season: i64,
    pub episodes: i64,
    pub monitored: i64,
    /// Episodes with a file.
    pub have: i64,
}
