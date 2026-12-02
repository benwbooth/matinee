//! Matinee looking after shows itself (after the Sonarr cutover): adding a
//! show, keeping its episodes in step with Skyhook (the TVDB order Sonarr
//! uses, so numbers match the library), monitoring by season and for new
//! seasons, and taking over Sonarr's shows, blocklist and history in one go.

use super::{catalog, metadata, movies, naming, sync};
use crate::auth::Owner;
use crate::error::{bad, AppResult};
use crate::library::import::Arr;
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{patch, post};
use axum::{Json, Router};
use chrono::{TimeDelta, Utc};
use matinee_core::{MetaTitle, TitleAcquire};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/acquire/series", post(add_api))
        .route("/api/acquire/title/{id}/season/{season}", patch(season_api))
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct AddSeries {
    pub tvdb: i64,
    pub monitored: Option<bool>,
    pub profile_id: Option<i64>,
    /// Which episodes to monitor when the show is new here: all, future,
    /// missing, pilot, first, latest or none. `seasons` overrides it.
    pub monitor: String,
    /// Monitor exactly these seasons (a request for seasons 1 and 2).
    pub seasons: Vec<i64>,
    /// standard, daily or anime; guessed when left out.
    pub series_type: Option<String>,
    /// Look for what's wanted straight away.
    pub search: bool,
}

async fn save_details(state: &AppState, id: i64, m: &MetaTitle) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE titles SET title = ?, sort_title = ?, year = COALESCE(?, year), overview = ?, status = ?, certification = ?, runtime = COALESCE(?, runtime),
            genres = ?, studio = ?, poster = COALESCE(?, poster), fanart = COALESCE(?, fanart), first_aired = ?, last_aired = ?, updated_at = ? WHERE id = ?",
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
    .bind(&m.first_aired)
    .bind(&m.last_aired)
    .bind(Utc::now().to_rfc3339())
    .bind(id)
    .execute(&state.db)
    .await?;
    for (k, v) in [("tvdb", m.tvdb_id.map(|x| x.to_string())), ("tmdb", m.tmdb_id.map(|x| x.to_string())), ("imdb", m.imdb_id.clone())] {
        if let Some(v) = v {
            sqlx::query("INSERT OR IGNORE INTO external_ids (title_id, kind, value) VALUES (?, ?, ?)").bind(id).bind(k).bind(v).execute(&state.db).await?;
        }
    }
    for a in &m.alternative_titles {
        let norm = crate::indexers::release::normalize(a);
        if !norm.is_empty() {
            sqlx::query("INSERT OR IGNORE INTO title_aliases (title_id, name, norm) VALUES (?, ?, ?)").bind(id).bind(a).bind(norm).execute(&state.db).await?;
        }
    }
    Ok(())
}

/// Episodes Skyhook has and Matinee doesn't yet get no file: their id is
/// the TVDB episode id, or (without one) a negative id that can't collide.
fn episode_key(e: &matinee_core::MetaEpisode) -> i64 {
    e.tvdb_id.unwrap_or(-(1_000_000_000 + e.season * 100_000 + e.number))
}

#[derive(Default, Debug, PartialEq)]
pub struct EpisodeSync {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
}

/// Brings a show's episodes in line with Skyhook: renumbered and renamed
/// episodes are updated, new ones added (monitored when `monitor_new` is
/// true and they're not specials), and episodes TVDB dropped are removed
/// unless they have a file, as Sonarr does.
pub async fn sync_episodes(state: &AppState, id: i64, m: &MetaTitle, monitor_new: bool) -> anyhow::Result<EpisodeSync> {
    let existing: Vec<(i64, i64, i64, i64, Option<String>)> = sqlx::query_as("SELECT id, source_id, season, number, file_path FROM episodes WHERE title_id = ?").bind(id).fetch_all(&state.db).await?;
    let by_key: HashMap<i64, usize> = existing.iter().enumerate().map(|(i, e)| (e.1, i)).collect();
    let by_number: HashMap<(i64, i64), usize> = existing.iter().enumerate().map(|(i, e)| ((e.2, e.3), i)).collect();
    let meta_keys: HashSet<i64> = m.episodes.iter().map(episode_key).collect();
    let mut matched: HashSet<usize> = HashSet::new();
    let mut out = EpisodeSync::default();
    // Which meta episode goes with which row: by id first, then by number.
    let mut plan: Vec<(Option<usize>, &matinee_core::MetaEpisode)> = Vec::new();
    for e in &m.episodes {
        let i = by_key.get(&episode_key(e)).copied().filter(|i| !matched.contains(i));
        if let Some(i) = i {
            matched.insert(i);
        }
        plan.push((i, e));
    }
    for p in plan.iter_mut().filter(|p| p.0.is_none()) {
        if let Some(i) = by_number.get(&(p.1.season, p.1.number)).copied().filter(|i| !matched.contains(i) && !meta_keys.contains(&existing[*i].1)) {
            matched.insert(i);
            p.0 = Some(i);
        }
    }
    let mut tx = state.db.begin().await?;
    for (i, e) in &plan {
        match i {
            Some(i) => {
                let row = &existing[*i];
                sqlx::query("UPDATE episodes SET season = ?, number = ?, name = ?, overview = ?, air_date = ?, air_date_utc = ?, runtime = COALESCE(?, runtime), absolute = ?, source_id = ? WHERE id = ?")
                    .bind(e.season)
                    .bind(e.number)
                    .bind(&e.title)
                    .bind(&e.overview)
                    .bind(&e.air_date)
                    .bind(&e.air_date_utc)
                    .bind(e.runtime)
                    .bind(e.absolute)
                    .bind(episode_key(e))
                    .bind(row.0)
                    .execute(&mut *tx)
                    .await?;
                out.updated += 1;
            }
            None => {
                sqlx::query(
                    "INSERT INTO episodes (title_id, season, number, name, overview, air_date, air_date_utc, runtime, monitored, source_id, absolute) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                     ON CONFLICT (title_id, source_id) DO NOTHING",
                )
                .bind(id)
                .bind(e.season)
                .bind(e.number)
                .bind(&e.title)
                .bind(&e.overview)
                .bind(&e.air_date)
                .bind(&e.air_date_utc)
                .bind(e.runtime.unwrap_or(0))
                .bind(monitor_new && e.season > 0)
                .bind(episode_key(e))
                .bind(e.absolute)
                .execute(&mut *tx)
                .await?;
                out.added += 1;
            }
        }
    }
    for (i, row) in existing.iter().enumerate() {
        if matched.contains(&i) || row.4.is_some() {
            continue;
        }
        let has_file: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM media_files WHERE episode_id = ? AND present = 1)").bind(row.0).fetch_one(&mut *tx).await?;
        if !has_file {
            sqlx::query("DELETE FROM episodes WHERE id = ?").bind(row.0).execute(&mut *tx).await?;
            out.removed += 1;
        }
    }
    tx.commit().await?;
    Ok(out)
}

/// Which episodes a new show monitors (Sonarr's "Monitor" choice when adding).
fn monitor_for(choice: &str, seasons: &[i64], e: &matinee_core::MetaEpisode, all: &[matinee_core::MetaEpisode]) -> bool {
    if e.season == 0 {
        return false;
    }
    if !seasons.is_empty() {
        return seasons.contains(&e.season);
    }
    let today = Utc::now().format("%Y-%m-%d").to_string();
    let first = all.iter().filter(|x| x.season > 0).map(|x| x.season).min().unwrap_or(1);
    let latest = all.iter().filter(|x| x.season > 0).map(|x| x.season).max().unwrap_or(1);
    match choice {
        "none" => false,
        "future" => e.air_date.as_deref().is_none_or(|d| d > today.as_str()),
        "pilot" => e.season == first && e.number == 1,
        "first" => e.season == first,
        "latest" => e.season == latest,
        _ => true,
    }
}

/// Adds a show to the library (or, when it's already here, monitors the
/// asked-for seasons). Returns the title id.
pub async fn add_series(state: &AppState, req: &AddSeries) -> anyhow::Result<i64> {
    let existing: Option<i64> = sqlx::query_scalar("SELECT title_id FROM external_ids x JOIN titles t ON t.id = x.title_id WHERE x.kind = 'tvdb' AND x.value = ? AND t.kind = 'series' LIMIT 1")
        .bind(req.tvdb.to_string())
        .fetch_optional(&state.db)
        .await?;
    let id = match existing {
        Some(id) => {
            sqlx::query("UPDATE titles SET monitored = COALESCE(?, monitored), quality_profile_id = COALESCE(?, quality_profile_id) WHERE id = ?").bind(req.monitored).bind(req.profile_id).bind(id).execute(&state.db).await?;
            // Asked for again: the asked-for seasons (or every season) are monitored.
            if req.seasons.is_empty() {
                sqlx::query("UPDATE episodes SET monitored = 1 WHERE title_id = ? AND season > 0").bind(id).execute(&state.db).await?;
            } else {
                for s in &req.seasons {
                    sqlx::query("UPDATE episodes SET monitored = 1 WHERE title_id = ? AND season = ?").bind(id).bind(s).execute(&state.db).await?;
                }
            }
            id
        }
        None => {
            let m = metadata::series(state, req.tvdb).await?;
            let n = naming::Naming::from_settings(state);
            let folder = naming::series_folder(&n, &m.title, m.year);
            let root = state.settings.text("naming.tv_root").trim_end_matches('/').to_owned();
            let now = Utc::now().to_rfc3339();
            let series_type = req.series_type.clone().filter(|t| matches!(t.as_str(), "standard" | "daily" | "anime")).unwrap_or_else(|| m.series_type.clone());
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO titles (kind, title, sort_title, year, path, monitored, added_at, updated_at, source, source_id, series_type, quality_profile_id)
                 VALUES ('series', ?, ?, ?, ?, ?, ?, ?, 'matinee', ?, ?, ?) RETURNING id",
            )
            .bind(&m.title)
            .bind(m.title.to_lowercase())
            .bind(m.year)
            .bind(format!("{root}/{folder}"))
            .bind(req.monitored.unwrap_or(true))
            .bind(&now)
            .bind(&now)
            .bind(req.tvdb)
            .bind(series_type)
            .bind(req.profile_id)
            .fetch_one(&state.db)
            .await?;
            save_details(state, id, &m).await?;
            sync_episodes(state, id, &m, false).await?;
            for e in &m.episodes {
                if monitor_for(&req.monitor, &req.seasons, e, &m.episodes) {
                    sqlx::query("UPDATE episodes SET monitored = 1 WHERE title_id = ? AND source_id = ?").bind(id).bind(episode_key(e)).execute(&state.db).await?;
                }
            }
            state.events.emit(crate::events::EventInput::new("acquire.added", matinee_core::Level::Info, "acquire", format!("Added {} ({})", m.title, m.year.map(|y| y.to_string()).unwrap_or_default()))).await;
            id
        }
    };
    if req.search {
        let state = state.clone();
        tokio::spawn(async move {
            if let Ok(cat) = catalog::load(&state).await {
                let eps: Vec<i64> = cat.episodes_of(id).iter().filter(|e| cat.episode_want(e).is_some()).map(|e| e.id).collect();
                if !eps.is_empty() {
                    let _ = sync::search_one(&state, &cat, id, &eps).await;
                }
            }
        });
    }
    Ok(id)
}

async fn add_api(State(state): State<AppState>, _: Owner, Json(req): Json<AddSeries>) -> AppResult<Json<i64>> {
    if req.tvdb <= 0 {
        return Err(bad("Pick a show."));
    }
    Ok(Json(add_series(&state, &req).await.map_err(|e| bad(format!("{e:#}")))?))
}

/// Fresh details and episodes for one show.
pub async fn refresh_one(state: &AppState, id: i64, tvdb: i64) -> anyhow::Result<EpisodeSync> {
    let m = metadata::series(state, tvdb).await?;
    save_details(state, id, &m).await?;
    let (monitored, monitor_new): (bool, String) = sqlx::query_as("SELECT monitored, monitor_new FROM titles WHERE id = ?").bind(id).fetch_one(&state.db).await?;
    sync_episodes(state, id, &m, monitored && monitor_new == "all").await
}

/// Twice a day, like Sonarr: new episodes and seasons, air dates, renames.
pub async fn refresh(state: &AppState) -> anyhow::Result<String> {
    let cutoff = (Utc::now() - TimeDelta::hours(12)).to_rfc3339();
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT t.id, x.value FROM titles t JOIN external_ids x ON x.title_id = t.id AND x.kind = 'tvdb' WHERE t.kind = 'series' AND t.source = 'matinee' AND t.updated_at < ? ORDER BY t.updated_at LIMIT 200",
    )
    .bind(&cutoff)
    .fetch_all(&state.db)
    .await?;
    let (mut ok, mut failed, mut added) = (0, 0, 0);
    for (id, tvdb) in rows {
        let Ok(tvdb) = tvdb.parse::<i64>() else { continue };
        match refresh_one(state, id, tvdb).await {
            Ok(s) => {
                ok += 1;
                added += s.added;
            }
            Err(_) => failed += 1,
        }
    }
    Ok(format!("{ok} shows refreshed, {added} new episodes{}", if failed > 0 { format!(", {failed} failed") } else { String::new() }))
}

#[derive(Deserialize)]
struct SeasonUpdate {
    monitored: bool,
}

/// Monitors (or stops monitoring) a whole season.
async fn season_api(State(state): State<AppState>, _: Owner, Path((id, season)): Path<(i64, i64)>, Json(u): Json<SeasonUpdate>) -> AppResult<Json<TitleAcquire>> {
    sqlx::query("UPDATE episodes SET monitored = ? WHERE title_id = ? AND season = ?").bind(u.monitored).bind(id).bind(season).execute(&state.db).await?;
    if u.monitored {
        sqlx::query("UPDATE titles SET monitored = 1 WHERE id = ?").bind(id).execute(&state.db).await?;
    }
    Ok(Json(movies::title_acquire(&state, id).await?))
}

/// Takes over from Sonarr: its shows become Matinee's own (episodes keyed by
/// TVDB id from now on), its blocklist and recent history come across, and
/// Matinee starts downloading shows itself. Refuses while Sonarr still has
/// something downloading.
pub async fn takeover_sonarr(state: &AppState) -> anyhow::Result<String> {
    let arr = Arr::new(state, "sonarr")?.ok_or_else(|| anyhow::anyhow!("Sonarr isn't set up in Matinee (or was already taken over)"))?;
    let queue = arr.get("queue?pageSize=100").await?;
    let waiting = queue.get("totalRecords").and_then(Value::as_i64).unwrap_or(0);
    if waiting > 0 {
        let names: Vec<String> = queue.get("records").and_then(Value::as_array).into_iter().flatten().filter_map(|r| r.get("title").and_then(Value::as_str).map(str::to_owned)).take(5).collect();
        anyhow::bail!("Sonarr still has {waiting} in its queue ({}); try again once it's empty", names.join(", "));
    }
    crate::library::import::run(state).await.ok();
    let (blocked, history) = movies::take_extras(state, &arr, "sonarr").await?;
    let series = arr.get("series").await?;
    let new_items: HashMap<i64, String> = series
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s.get("id")?.as_i64()?, s.get("monitorNewItems").and_then(Value::as_str).unwrap_or("all").to_owned())))
        .collect();
    let rows: Vec<(i64, i64)> = sqlx::query_as("SELECT id, source_id FROM titles WHERE source = 'sonarr'").fetch_all(&state.db).await?;
    for (id, sid) in &rows {
        let tvdb: Option<i64> = sqlx::query_scalar("SELECT CAST(value AS INTEGER) FROM external_ids WHERE title_id = ? AND kind = 'tvdb'").bind(id).fetch_optional(&state.db).await?;
        sqlx::query("INSERT OR IGNORE INTO external_ids (title_id, kind, value) VALUES (?, 'sonarr', ?)").bind(id).bind(sid.to_string()).execute(&state.db).await?;
        // Sonarr's episode ids step aside (negative) so TVDB ids can't collide;
        // the first refresh below gives every episode its TVDB id.
        sqlx::query("UPDATE episodes SET source_id = -source_id WHERE title_id = ? AND source_id > 0").bind(id).execute(&state.db).await?;
        let monitor_new = new_items.get(sid).map(|m| if m == "none" { "none" } else { "all" }).unwrap_or("all");
        sqlx::query("UPDATE titles SET source = 'matinee', source_id = ?, monitor_new = ? WHERE id = ?").bind(tvdb.unwrap_or(-id)).bind(monitor_new).bind(id).execute(&state.db).await?;
    }
    let mut set = matinee_core::SettingsUpdate::new();
    set.insert("acquire.series_mode".into(), json!("matinee"));
    set.insert("library.sonarr_url".into(), json!(""));
    state.settings.update(&state.db, set, None).await.map_err(|e| anyhow::anyhow!(e))?;
    // Episode ids from TVDB straight away, so nothing waits on the next refresh.
    let mut refreshed = 0;
    let mut problems = Vec::new();
    for (id, _) in &rows {
        let tvdb: Option<i64> = sqlx::query_scalar("SELECT CAST(value AS INTEGER) FROM external_ids WHERE title_id = ? AND kind = 'tvdb'").bind(id).fetch_optional(&state.db).await?;
        let Some(tvdb) = tvdb else { continue };
        match refresh_one(state, *id, tvdb).await {
            Ok(_) => refreshed += 1,
            Err(e) => problems.push(format!("{id}: {e:#}")),
        }
    }
    state
        .events
        .emit(crate::events::EventInput::new("acquire.takeover", matinee_core::Level::Info, "acquire", format!("Matinee took over shows from Sonarr: {} shows, {blocked} blocklisted releases, {history} history entries", rows.len())))
        .await;
    let mut msg = format!("Took over {} shows ({refreshed} refreshed from TVDB), {blocked} blocklisted releases and {history} history entries from Sonarr. Matinee now downloads shows itself; Sonarr can be switched off.", rows.len());
    if !problems.is_empty() {
        msg.push_str(&format!(" {} shows couldn't be refreshed yet (the twice-daily refresh tries again): {}", problems.len(), problems.join("; ")));
    }
    Ok(msg)
}
