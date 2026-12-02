//! Show and movie details from the same public services Sonarr and Radarr
//! use: Skyhook (TVDB order, so episode numbers match the library) and
//! Radarr's TMDB proxy. No keys needed.

use crate::auth::Owner;
use crate::error::{bad, AppResult};
use crate::AppState;
use anyhow::Context;
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use matinee_core::{MetaEpisode, MetaTitle};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/metadata/search", get(search))
        .route("/api/metadata/series/{tvdb}", get(series_api))
        .route("/api/metadata/movie/{tmdb}", get(movie_api))
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(30)).user_agent(concat!("Matinee/", env!("CARGO_PKG_VERSION"))).build().unwrap_or_default()
}

pub(crate) fn skyhook(state: &AppState) -> String {
    state.settings.text("metadata.skyhook_url").trim_end_matches('/').to_owned()
}

pub(crate) fn radarr_api(state: &AppState) -> String {
    state.settings.text("metadata.radarr_url").trim_end_matches('/').to_owned()
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str().map(str::to_owned).or_else(|| x.as_i64().map(|n| n.to_string()))).unwrap_or_default()
}
fn opt(v: &Value, k: &str) -> Option<String> {
    Some(s(v, k)).filter(|x| !x.is_empty())
}
fn int(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).filter(|n| *n > 0)
}
fn image(v: &Value, key: &str, kind: &str) -> Option<String> {
    v.get(key)?.as_array()?.iter().find(|i| s(i, "CoverType").eq_ignore_ascii_case(kind) || s(i, "coverType").eq_ignore_ascii_case(kind)).and_then(|i| opt(i, "url").or_else(|| opt(i, "Url")))
}
fn strings(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned).or_else(|| x.get("Title").and_then(Value::as_str).map(str::to_owned))).collect()).unwrap_or_default()
}

fn series_of(v: &Value) -> MetaTitle {
    MetaTitle {
        kind: "series".into(),
        tvdb_id: int(v, "tvdbId"),
        tmdb_id: int(v, "tmdbId"),
        imdb_id: opt(v, "imdbId"),
        title: s(v, "title"),
        year: opt(v, "firstAired").and_then(|d| d.get(..4).and_then(|y| y.parse().ok())),
        overview: s(v, "overview"),
        status: s(v, "status"),
        runtime: int(v, "runtime"),
        network: s(v, "network"),
        genres: strings(v, "genres"),
        certification: s(v, "contentRating"),
        original_language: s(v, "originalLanguage"),
        poster: image(v, "images", "poster"),
        fanart: image(v, "images", "fanart"),
        first_aired: opt(v, "firstAired"),
        last_aired: opt(v, "lastAired"),
        seasons: v.get("seasons").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.get("seasonNumber").and_then(Value::as_i64)).collect()).unwrap_or_default(),
        series_type: guess_series_type(v),
        alternative_titles: v.get("alternateTitles").and_then(Value::as_array).map(|a| a.iter().filter_map(|t| t.get("title").and_then(Value::as_str).map(str::to_owned)).collect()).unwrap_or_default(),
        episodes: v
            .get("episodes")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|e| MetaEpisode {
                        tvdb_id: int(e, "tvdbId"),
                        season: e.get("seasonNumber").and_then(Value::as_i64).unwrap_or(0),
                        number: e.get("episodeNumber").and_then(Value::as_i64).unwrap_or(0),
                        absolute: int(e, "absoluteEpisodeNumber"),
                        title: s(e, "title"),
                        overview: s(e, "overview"),
                        air_date: opt(e, "airDate"),
                        air_date_utc: opt(e, "airDateUtc"),
                        runtime: int(e, "runtime"),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        ..Default::default()
    }
}

/// Sonarr leaves this to the person adding a show; for shows Matinee adds
/// itself, Japanese animation is anime (absolute numbers) and the rest standard.
fn guess_series_type(v: &Value) -> String {
    let japanese = matches!(s(v, "originalLanguage").to_lowercase().as_str(), "ja" | "jpn" | "japanese") || s(v, "originalCountry").eq_ignore_ascii_case("jp") || s(v, "originalCountry").eq_ignore_ascii_case("jpn");
    let animated = strings(v, "genres").iter().any(|g| g.eq_ignore_ascii_case("anime") || g.eq_ignore_ascii_case("animation"));
    if japanese && animated { "anime" } else { "standard" }.into()
}

fn movie_of(v: &Value) -> MetaTitle {
    MetaTitle {
        kind: "movie".into(),
        tmdb_id: int(v, "TmdbId"),
        imdb_id: opt(v, "ImdbId"),
        title: s(v, "Title"),
        year: int(v, "Year"),
        overview: s(v, "Overview"),
        status: s(v, "Status"),
        runtime: int(v, "Runtime"),
        network: s(v, "Studio"),
        genres: strings(v, "Genres"),
        certification: v
            .get("Certifications")
            .and_then(Value::as_array)
            .and_then(|a| a.iter().find(|c| s(c, "Country") == "US").map(|c| s(c, "Certification")))
            .unwrap_or_default(),
        original_language: s(v, "OriginalLanguage"),
        poster: image(v, "Images", "poster"),
        fanart: image(v, "Images", "fanart"),
        in_cinemas: opt(v, "InCinema"),
        digital_release: opt(v, "DigitalRelease"),
        physical_release: opt(v, "PhysicalRelease"),
        alternative_titles: strings(v, "AlternativeTitles"),
        ..Default::default()
    }
}

async fn get_json(url: &str) -> anyhow::Result<Value> {
    let res = http().get(url).send().await.map_err(|e| anyhow::anyhow!("can't reach the metadata service ({})", e.without_url()))?;
    if res.status().as_u16() == 404 {
        anyhow::bail!("not found");
    }
    Ok(res.error_for_status()?.json().await?)
}

/// A show with all its episodes (TVDB order).
pub async fn series(state: &AppState, tvdb: i64) -> anyhow::Result<MetaTitle> {
    Ok(series_of(&get_json(&format!("{}/v1/tvdb/shows/en/{tvdb}", skyhook(state))).await.context("Skyhook")?))
}

pub async fn movie(state: &AppState, tmdb: i64) -> anyhow::Result<MetaTitle> {
    Ok(movie_of(&get_json(&format!("{}/v1/movie/{tmdb}", radarr_api(state))).await.context("Radarr's metadata service")?))
}

/// Which library title this is, if any.
async fn in_library(state: &AppState, t: &mut MetaTitle) {
    for (k, v) in [("tvdb", t.tvdb_id.map(|x| x.to_string())), ("tmdb", t.tmdb_id.map(|x| x.to_string())), ("imdb", t.imdb_id.clone())] {
        if t.title_id.is_none()
            && let Some(v) = v {
                t.title_id = sqlx::query_scalar("SELECT title_id FROM external_ids WHERE kind = ? AND value = ? LIMIT 1").bind(k).bind(v).fetch_optional(&state.db).await.ok().flatten();
            }
    }
}

#[derive(Deserialize)]
struct SearchQuery {
    term: String,
    /// series or movie
    #[serde(default)]
    kind: String,
}

/// Search by name, or "tvdb:123", "tmdb:123", "imdb:tt123".
async fn search(State(state): State<AppState>, _: Owner, q: Query<SearchQuery>) -> AppResult<Json<Vec<MetaTitle>>> {
    let term = q.term.trim();
    if term.len() < 2 {
        return Err(bad("Type at least two letters."));
    }
    Ok(Json(search_titles(&state, &q.kind, term).await.map_err(|e| bad(format!("{e:#}")))?))
}

/// Shows or movies by name, or "tvdb:123", "tmdb:123", "imdb:tt123", each
/// marked with its library title when it's already there.
pub async fn search_titles(state: &AppState, kind: &str, term: &str) -> anyhow::Result<Vec<MetaTitle>> {
    let term = term.trim();
    let enc: String = url::form_urlencoded::byte_serialize(term.as_bytes()).collect();
    let mut out = if kind == "movie" {
        if let Some(id) = term.strip_prefix("tmdb:").and_then(|x| x.trim().parse().ok()) {
            vec![movie(state, id).await?]
        } else if let Some(imdb) = term.strip_prefix("imdb:") {
            get_json(&format!("{}/v1/movie/imdb/{}", radarr_api(state), imdb.trim())).await?.as_array().and_then(|a| a.first()).map(movie_of).into_iter().collect()
        } else {
            let v = get_json(&format!("{}/v1/search?q={enc}", radarr_api(state))).await?;
            v.as_array().map(|a| a.iter().take(20).map(movie_of).collect()).unwrap_or_default()
        }
    } else if let Some(id) = term.strip_prefix("tvdb:").and_then(|x| x.trim().parse().ok()) {
        let mut one = series(state, id).await?;
        one.episodes.clear();
        vec![one]
    } else {
        let v = get_json(&format!("{}/v1/tvdb/search/en/?term={enc}", skyhook(state))).await?;
        v.as_array().map(|a| a.iter().take(20).map(series_of).collect()).unwrap_or_default()
    };
    for t in &mut out {
        in_library(state, t).await;
    }
    Ok(out)
}

async fn series_api(State(state): State<AppState>, _: Owner, Path(tvdb): Path<i64>) -> AppResult<Json<MetaTitle>> {
    let mut t = series(&state, tvdb).await.map_err(|e| bad(format!("{e:#}")))?;
    in_library(&state, &mut t).await;
    Ok(Json(t))
}

async fn movie_api(State(state): State<AppState>, _: Owner, Path(tmdb): Path<i64>) -> AppResult<Json<MetaTitle>> {
    let mut t = movie(&state, tmdb).await.map_err(|e| bad(format!("{e:#}")))?;
    in_library(&state, &mut t).await;
    Ok(Json(t))
}
