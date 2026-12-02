//! Matinee looking after movies itself (after the Radarr cutover): adding a
//! movie, keeping its details fresh from Radarr's metadata service, the
//! per-title monitoring and profile, searching now, and taking over Radarr's
//! movies, blocklist and history in one go.

use super::{catalog, metadata, naming, sync};
use crate::auth::Owner;
use crate::error::{bad, AppError, AppResult};
use crate::library::import::Arr;
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{patch, post};
use axum::{Json, Router};
use chrono::{TimeDelta, Utc};
use matinee_core::{MetaTitle, TitleAcquire};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/acquire/movies", post(add_api))
        .route("/api/acquire/title/{id}", patch(update_title).get(get_title))
        .route("/api/acquire/title/{id}/search", post(search_title))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AddMovie {
    pub tmdb: i64,
    pub monitored: Option<bool>,
    pub profile_id: Option<i64>,
    /// announced, inCinemas or released
    pub min_availability: Option<String>,
    /// Look for it straight away.
    pub search: bool,
}

fn date(s: &Option<String>) -> Option<String> {
    s.as_ref().map(|d| d.get(..10).unwrap_or(d).to_owned())
}

async fn save_details(state: &AppState, id: i64, m: &MetaTitle) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE titles SET title = ?, sort_title = ?, year = COALESCE(?, year), overview = ?, status = ?, certification = ?, runtime = COALESCE(?, runtime),
            genres = ?, studio = ?, poster = COALESCE(?, poster), fanart = COALESCE(?, fanart), release_digital = ?, release_physical = ?, in_cinemas = ?,
            updated_at = ? WHERE id = ?",
    )
    .bind(&m.title)
    .bind(m.title.to_lowercase().trim_start_matches("the ").to_owned())
    .bind(m.year)
    .bind(&m.overview)
    .bind(&m.status)
    .bind(&m.certification)
    .bind(m.runtime)
    .bind(serde_json::to_string(&m.genres)?)
    .bind(&m.network)
    .bind(&m.poster)
    .bind(&m.fanart)
    .bind(date(&m.digital_release))
    .bind(date(&m.physical_release))
    .bind(date(&m.in_cinemas))
    .bind(Utc::now().to_rfc3339())
    .bind(id)
    .execute(&state.db)
    .await?;
    for a in &m.alternative_titles {
        let norm = crate::indexers::release::normalize(a);
        if !norm.is_empty() {
            sqlx::query("INSERT OR IGNORE INTO title_aliases (title_id, name, norm) VALUES (?, ?, ?)").bind(id).bind(a).bind(norm).execute(&state.db).await?;
        }
    }
    Ok(())
}

/// Adds a movie to the library (or updates one already there).
pub async fn add_movie(state: &AppState, req: &AddMovie) -> anyhow::Result<i64> {
    let existing: Option<i64> = sqlx::query_scalar("SELECT title_id FROM external_ids WHERE kind = 'tmdb' AND value = ? LIMIT 1").bind(req.tmdb.to_string()).fetch_optional(&state.db).await?;
    let id = match existing {
        Some(id) => id,
        None => {
            let m = metadata::movie(state, req.tmdb).await?;
            let n = naming::Naming::from_settings(state);
            let folder = naming::movie_folder(&n, &naming::MovieName { title: &m.title, year: m.year, quality_full: String::new(), release_group: "", imdb: m.imdb_id.as_deref(), tmdb: m.tmdb_id, edition: "" });
            let root = state.settings.text("naming.movie_root").trim_end_matches('/').to_owned();
            let now = Utc::now().to_rfc3339();
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO titles (kind, title, sort_title, year, path, monitored, added_at, updated_at, source, source_id) VALUES ('movie', ?, ?, ?, ?, 1, ?, ?, 'matinee', ?) RETURNING id",
            )
            .bind(&m.title)
            .bind(m.title.to_lowercase())
            .bind(m.year)
            .bind(format!("{root}/{folder}"))
            .bind(&now)
            .bind(&now)
            .bind(req.tmdb)
            .fetch_one(&state.db)
            .await?;
            for (k, v) in [("tmdb", Some(req.tmdb.to_string())), ("imdb", m.imdb_id.clone())] {
                if let Some(v) = v {
                    sqlx::query("INSERT OR IGNORE INTO external_ids (title_id, kind, value) VALUES (?, ?, ?)").bind(id).bind(k).bind(v).execute(&state.db).await?;
                }
            }
            save_details(state, id, &m).await?;
            state.events.emit(crate::events::EventInput::new("acquire.added", matinee_core::Level::Info, "acquire", format!("Added {} ({})", m.title, m.year.map(|y| y.to_string()).unwrap_or_default()))).await;
            id
        }
    };
    sqlx::query("UPDATE titles SET monitored = COALESCE(?, monitored), quality_profile_id = COALESCE(?, quality_profile_id), min_availability = COALESCE(?, min_availability) WHERE id = ?")
        .bind(req.monitored)
        .bind(req.profile_id)
        .bind(&req.min_availability)
        .bind(id)
        .execute(&state.db)
        .await?;
    if req.search {
        let state = state.clone();
        tokio::spawn(async move {
            if let Ok(cat) = catalog::load(&state).await {
                let _ = sync::search_one(&state, &cat, id, &[]).await;
            }
        });
    }
    Ok(id)
}

async fn add_api(State(state): State<AppState>, _: Owner, Json(req): Json<AddMovie>) -> AppResult<Json<i64>> {
    if req.tmdb <= 0 {
        return Err(bad("Pick a movie."));
    }
    Ok(Json(add_movie(&state, &req).await.map_err(|e| bad(format!("{e:#}")))?))
}

/// Fresh details for Matinee's own movies (release dates move), twice a day.
pub async fn refresh(state: &AppState) -> anyhow::Result<String> {
    let cutoff = (Utc::now() - TimeDelta::hours(12)).to_rfc3339();
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT t.id, x.value FROM titles t JOIN external_ids x ON x.title_id = t.id AND x.kind = 'tmdb' WHERE t.kind = 'movie' AND t.source = 'matinee' AND t.updated_at < ? ORDER BY t.updated_at LIMIT 200",
    )
    .bind(&cutoff)
    .fetch_all(&state.db)
    .await?;
    let (mut ok, mut failed) = (0, 0);
    for (id, tmdb) in rows {
        let Ok(tmdb) = tmdb.parse::<i64>() else { continue };
        match metadata::movie(state, tmdb).await {
            Ok(m) => {
                save_details(state, id, &m).await?;
                ok += 1;
            }
            Err(_) => failed += 1,
        }
    }
    Ok(format!("{ok} movies refreshed{}", if failed > 0 { format!(", {failed} failed") } else { String::new() }))
}

async fn get_title(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<Json<TitleAcquire>> {
    Ok(Json(title_acquire(&state, id).await?))
}

pub(super) async fn title_acquire(state: &AppState, id: i64) -> AppResult<TitleAcquire> {
    let r = sqlx::query("SELECT kind, monitored, quality_profile_id, min_availability, source, monitor_new, series_type, COALESCE(monitored_parts, '') AS monitored_parts, COALESCE(event_types, '') AS event_types, keep, delete_after_days FROM titles WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let kind: String = r.get("kind");
    Ok(TitleAcquire {
        monitored: r.get("monitored"),
        profile_id: r.get("quality_profile_id"),
        min_availability: r.get("min_availability"),
        managed: sync::mode(state, &kind) == "matinee",
        mode: sync::mode(state, &kind),
        monitor_new: r.get("monitor_new"),
        series_type: r.get("series_type"),
        monitored_parts: r.get("monitored_parts"),
        event_types: r.get("event_types"),
        keep: r.get::<i64, _>("keep") != 0,
        delete_after_days: r.get("delete_after_days"),
        seasons: sqlx::query_as::<_, (i64, i64, i64, i64)>(
            "SELECT season, COUNT(*), SUM(monitored), SUM(file_path IS NOT NULL OR EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = episodes.id AND f.present = 1)) FROM episodes WHERE title_id = ? GROUP BY season ORDER BY season",
        )
        .bind(id)
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .map(|(season, episodes, monitored, have)| matinee_core::SeasonMonitor { season, episodes, monitored, have })
        .collect(),
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TitleUpdate {
    monitored: Option<bool>,
    /// 0 = the default profile for its kind.
    profile_id: Option<i64>,
    min_availability: Option<String>,
    /// Shows: all or none.
    monitor_new: Option<String>,
    /// Shows: standard, daily or anime.
    series_type: Option<String>,
    /// Sports: card parts, comma-separated.
    monitored_parts: Option<String>,
    /// Sports: event types, comma-separated.
    event_types: Option<String>,
    /// Never cleaned up.
    keep: Option<bool>,
    /// Sports: delete event files this many days after the event (0 = off).
    delete_after_days: Option<i64>,
}

/// Monitoring, profile and (movies) when it counts as out.
async fn update_title(State(state): State<AppState>, _: Owner, Path(id): Path<i64>, Json(u): Json<TitleUpdate>) -> AppResult<Json<TitleAcquire>> {
    if let Some(m) = &u.min_availability
        && !matches!(m.as_str(), "announced" | "inCinemas" | "released") {
            return Err(bad("When it counts as out: announced, in cinemas or released."));
        }
    if u.monitor_new.as_deref().is_some_and(|m| !matches!(m, "all" | "none")) {
        return Err(bad("New seasons: all or none."));
    }
    if u.series_type.as_deref().is_some_and(|m| !matches!(m, "standard" | "daily" | "anime")) {
        return Err(bad("Kind of show: standard, daily or anime."));
    }
    sqlx::query("UPDATE titles SET monitored = COALESCE(?, monitored), min_availability = COALESCE(?, min_availability), monitor_new = COALESCE(?, monitor_new), series_type = COALESCE(?, series_type) WHERE id = ?")
        .bind(u.monitored)
        .bind(&u.min_availability)
        .bind(&u.monitor_new)
        .bind(&u.series_type)
        .bind(id)
        .execute(&state.db)
        .await?;
    if let Some(parts) = &u.monitored_parts {
        // The league's choice applies to its upcoming events too, as in Sportarr.
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        sqlx::query("UPDATE titles SET monitored_parts = ? WHERE id = ?").bind(parts).bind(id).execute(&state.db).await?;
        sqlx::query("UPDATE episodes SET monitored_parts = ? WHERE title_id = ? AND (air_date IS NULL OR air_date >= ?)").bind(parts).bind(id).bind(today).execute(&state.db).await?;
    }
    if let Some(types) = &u.event_types {
        sqlx::query("UPDATE titles SET event_types = ? WHERE id = ?").bind(types).bind(id).execute(&state.db).await?;
    }
    if u.delete_after_days.is_some_and(|d| !(0..=3650).contains(&d)) {
        return Err(bad("Delete after: between 0 and 3650 days."));
    }
    sqlx::query("UPDATE titles SET keep = COALESCE(?, keep), delete_after_days = COALESCE(?, delete_after_days) WHERE id = ?")
        .bind(u.keep)
        .bind(u.delete_after_days)
        .bind(id)
        .execute(&state.db)
        .await?;
    if let Some(p) = u.profile_id {
        sqlx::query("UPDATE titles SET quality_profile_id = ? WHERE id = ?").bind((p > 0).then_some(p)).bind(id).execute(&state.db).await?;
    }
    Ok(Json(title_acquire(&state, id).await?))
}

/// Searches now for everything wanted of a title.
async fn search_title(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<Json<String>> {
    let cat = catalog::load(&state).await?;
    let t = cat.titles.get(&id).ok_or(AppError::NotFound)?;
    let eps: Vec<i64> = if t.kind == "movie" { Vec::new() } else { cat.episodes_of(id).iter().filter(|e| cat.episode_want(e).is_some()).map(|e| e.id).collect() };
    if t.kind != "movie" && eps.is_empty() {
        return Ok(Json("Nothing of it is wanted right now".into()));
    }
    let (picks, grabbed) = sync::search_one(&state, &cat, id, &eps).await.map_err(|e| bad(format!("{e:#}")))?;
    Ok(Json(match (picks, grabbed) {
        (_, g) if g > 0 => format!("Downloading {g}"),
        (p, _) if p > 0 => format!("Found {p} (shadow mode: written down, not downloaded)"),
        _ => "Nothing better found".into(),
    }))
}

/// Takes over from Radarr: its movies become Matinee's own, its blocklist and
/// recent history come across, and Matinee starts downloading movies itself.
/// Refuses while Radarr still has something downloading.
pub async fn takeover_radarr(state: &AppState) -> anyhow::Result<String> {
    let arr = Arr::new(state, "radarr")?.ok_or_else(|| anyhow::anyhow!("Radarr isn't set up in Matinee (or was already taken over)"))?;
    let queue = arr.get("queue?pageSize=100").await?;
    let waiting = queue.get("totalRecords").and_then(Value::as_i64).unwrap_or(0);
    if waiting > 0 {
        anyhow::bail!("Radarr is still downloading {waiting}; try again once its queue is empty");
    }
    // One last import, so nothing Radarr knows is missed.
    crate::library::import::run(state).await.ok();
    let (blocked, history) = take_extras(state, &arr, "radarr").await?;
    // Radarr's movies become Matinee's own (keyed by TMDB id from now on).
    let rows: Vec<(i64, i64)> = sqlx::query_as("SELECT id, source_id FROM titles WHERE source = 'radarr'").fetch_all(&state.db).await?;
    for (id, rid) in &rows {
        let tmdb: Option<i64> = sqlx::query_scalar("SELECT CAST(value AS INTEGER) FROM external_ids WHERE title_id = ? AND kind = 'tmdb'").bind(id).fetch_optional(&state.db).await?;
        sqlx::query("INSERT OR IGNORE INTO external_ids (title_id, kind, value) VALUES (?, 'radarr', ?)").bind(id).bind(rid.to_string()).execute(&state.db).await?;
        sqlx::query("UPDATE titles SET source = 'matinee', source_id = ? WHERE id = ?").bind(tmdb.unwrap_or(-id)).bind(id).execute(&state.db).await?;
    }
    let mut set = matinee_core::SettingsUpdate::new();
    set.insert("acquire.movie_mode".into(), json!("matinee"));
    set.insert("library.radarr_url".into(), json!(""));
    state.settings.update(&state.db, set, None).await.map_err(|e| anyhow::anyhow!(e))?;
    state
        .events
        .emit(crate::events::EventInput::new("acquire.takeover", matinee_core::Level::Info, "acquire", format!("Matinee took over movies from Radarr: {} movies, {blocked} blocklisted releases, {history} history entries", rows.len())))
        .await;
    Ok(format!("Took over {} movies, {blocked} blocklisted releases and {history} history entries from Radarr. Matinee now downloads movies itself; Radarr can be switched off.", rows.len()))
}

/// Brings an app's blocklist and recent history (grabs, imports, failures)
/// across into Matinee. Run before the app's titles are converted.
pub(super) async fn take_extras(state: &AppState, arr: &Arr, app: &str) -> anyhow::Result<(usize, usize)> {
    let (parent, name) = match app {
        "radarr" => ("movieId", "Radarr"),
        "sportarr" => ("seriesId", "Sportarr"),
        _ => ("seriesId", "Sonarr"),
    };
    let title_of = |rid: i64| async move { sqlx::query_scalar::<_, i64>("SELECT id FROM titles WHERE source = ? AND source_id = ?").bind(app).bind(rid).fetch_optional(&state.db).await.ok().flatten() };
    let mut blocked = 0;
    let bl = arr.get("blocklist?pageSize=1000").await.unwrap_or(Value::Null);
    for r in bl.get("records").and_then(Value::as_array).into_iter().flatten() {
        let Some(title) = r.get("sourceTitle").and_then(Value::as_str) else { continue };
        let tid = match r.get(parent).and_then(Value::as_i64) {
            Some(m) => title_of(m).await,
            None => None,
        };
        sqlx::query("INSERT INTO release_blocklist (title_id, release_title, norm, reason, at) VALUES (?, ?, ?, ?, ?)")
            .bind(tid)
            .bind(title)
            .bind(crate::indexers::release::normalize(title))
            .bind(format!("From {name}'s blocklist{}", r.get("message").and_then(Value::as_str).map(|m| format!(": {m}")).unwrap_or_default()))
            .bind(r.get("date").and_then(Value::as_str).unwrap_or_default())
            .execute(&state.db)
            .await?;
        blocked += 1;
    }
    let mut history = 0;
    let h = arr.get("history?pageSize=500&sortKey=date&sortDirection=descending").await.unwrap_or(Value::Null);
    for r in h.get("records").and_then(Value::as_array).into_iter().flatten() {
        let what = match r.get("eventType").and_then(Value::as_str).unwrap_or_default() {
            "grabbed" => "Grabbed",
            "downloadFolderImported" | "movieFileImported" | "seriesFolderImported" => "Imported",
            "downloadFailed" => "Download failed",
            "movieFileDeleted" | "episodeFileDeleted" => "Deleted",
            "movieFileRenamed" | "episodeFileRenamed" => "Renamed",
            _ => continue,
        };
        let title = r.get("sourceTitle").and_then(Value::as_str).unwrap_or_default();
        sqlx::query("INSERT INTO events (at, kind, level, source, message, data) VALUES (?, ?, 'info', 'acquire', ?, ?)")
            .bind(r.get("date").and_then(Value::as_str).unwrap_or_default())
            .bind(format!("{app}.history"))
            .bind(format!("{name}: {what} {title}"))
            .bind(json!({ parent: r.get(parent), "episodeId": r.get("episodeId"), "quality": r.pointer("/quality/quality/name") }).to_string())
            .execute(&state.db)
            .await?;
        history += 1;
    }
    Ok((blocked, history))
}
