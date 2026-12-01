//! Library types: cards for grids and rows, and a title's full page.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleCard {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    pub poster: Option<String>,
    pub fanart: Option<String>,
    pub certification: String,
    pub rating: Option<f64>,
    /// Files on disk / episodes known (series) or 1/1 (movie with a file).
    pub files: i64,
    pub episodes: i64,
    /// Watched fraction for this person (0..1).
    pub watched: f64,
    /// For "continue watching": seconds in, and the episode it's about.
    pub position: Option<i64>,
    pub subtitle: Option<String>,
    pub episode_id: Option<i64>,
    /// Continue watching / Up next: the card plays straight away (its file is on the drive).
    #[serde(default)]
    pub playable: bool,
    /// Kids: not allowed yet (shown with a Request button).
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeRow {
    pub key: String,
    pub title: String,
    pub items: Vec<TitleCard>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryPage {
    pub items: Vec<TitleCard>,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileInfo {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub quality: String,
    pub resolution: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub audio_channels: Option<f64>,
    pub hdr: String,
    pub languages: String,
    pub subtitles: String,
    pub duration: String,
    pub release_group: String,
    pub present: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpisodeRow {
    pub id: i64,
    pub season: i64,
    pub number: i64,
    pub name: String,
    pub overview: String,
    pub air_date: Option<String>,
    pub runtime: i64,
    pub played: bool,
    pub position: i64,
    pub file: Option<FileInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    pub person_id: i64,
    pub name: String,
    pub role: String,
    pub character: String,
    pub image: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollectionRef {
    pub id: i64,
    pub name: String,
    pub titles: Vec<TitleCard>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleDetail {
    pub card: TitleCard,
    pub original_title: Option<String>,
    pub overview: String,
    pub status: String,
    pub runtime: i64,
    pub genres: Vec<String>,
    pub studio: String,
    pub first_aired: Option<String>,
    pub last_aired: Option<String>,
    pub release_digital: Option<String>,
    pub release_physical: Option<String>,
    pub in_cinemas: Option<String>,
    pub path: Option<String>,
    pub monitored: bool,
    pub source: String,
    pub trailer: Option<String>,
    pub ids: Vec<(String, String)>,
    pub episodes: Vec<EpisodeRow>,
    pub files: Vec<FileInfo>,
    pub credits: Vec<Credit>,
    pub collections: Vec<CollectionRef>,
    pub played: bool,
    pub position: i64,
    pub favorite: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnmatchedFile {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub added_at: String,
}
