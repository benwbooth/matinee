//! The calendar: episodes, movie releases and sports events (phase 9).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarEvent {
    /// episode, cinema, digital, physical or sports
    pub kind: String,
    pub title_id: i64,
    pub episode_id: Option<i64>,
    pub title: String,
    /// "S02E05 · The Name", "In cinemas", "UFC 335 · Main Card"
    pub subtitle: String,
    /// RFC 3339 start (UTC), or a plain date for all-day ones.
    pub start: String,
    pub all_day: bool,
    /// Minutes.
    pub runtime: i64,
    /// downloaded, missing, upcoming, airing or unmonitored
    pub status: String,
    pub monitored: bool,
    pub poster: Option<String>,
    /// Sports: on right now.
    pub live: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarFeed {
    /// The private iCal address (shown once, when made).
    pub ics: Option<String>,
    pub json: Option<String>,
    pub exists: bool,
    pub created_at: Option<String>,
    pub last_used: Option<String>,
}
