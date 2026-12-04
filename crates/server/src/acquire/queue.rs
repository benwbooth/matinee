//! Matinee's own download queue, from grab to library. It never waits for a
//! person (Ben's rule): a download that stalls, fails, turns out dangerous or
//! has nothing to import is blocklisted, removed, and the next best release
//! is searched for straight away. The janitor's rules carry over as they
//! were: dangerous or video-less downloads at once, a stalled one after 10
//! minutes, any other import failure after 15, an episode whose title is
//! still "TBA" waits (briefly) for its real name, and an unmounted drive is
//! never blamed on the download.

use super::catalog;
use super::importer::{self, Problem};
use super::sync::{self, Grab};
use crate::auth::Owner;
use crate::error::AppResult;
use crate::indexers::engine::Release;
use crate::indexers::release;
use crate::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Json, Router};
use chrono::{DateTime, TimeDelta, Utc};
use matinee_core::{BlocklistEntry, QueueItem};
use serde_json::Value;
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/acquire/queue", get(list))
        .route("/api/acquire/blocklist", get(list_blocklist))
        .route("/api/acquire/blocklist/{id}", delete(unblock))
}

const STALLED_GRACE: TimeDelta = TimeDelta::minutes(10);
/// Premiumize queues a release it doesn't have before fetching it.
const PREMIUMIZE_STALLED_GRACE: TimeDelta = TimeDelta::minutes(30);
const IMPORT_GRACE: TimeDelta = TimeDelta::minutes(15);
const TBA_WAIT: TimeDelta = TimeDelta::hours(6);

/// Records a grab in the queue.
#[allow(clippy::too_many_arguments)]
pub async fn track(state: &AppState, decision_id: i64, title_id: i64, episode_ids: &[i64], release_title: &str, indexer_id: i64, quality: &str, g: &Grab) {
    let now = Utc::now().to_rfc3339();
    let _ = sqlx::query(
        "INSERT INTO acquire_downloads (decision_id, title_id, episode_ids, release_title, indexer_id, quality, route, hash, state, added_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'downloading', ?, ?)",
    )
    .bind(decision_id)
    .bind(title_id)
    .bind(serde_json::to_string(episode_ids).unwrap_or_else(|_| "[]".into()))
    .bind(release_title)
    .bind(indexer_id)
    .bind(quality)
    .bind(g.route)
    .bind(&g.hash)
    .bind(&now)
    .bind(&now)
    .execute(&state.db)
    .await;
}

/// Something is already downloading for these episodes (or this movie).
pub async fn busy(state: &AppState, title_id: i64, episode_ids: &[i64]) -> bool {
    let rows: Vec<String> = sqlx::query_scalar("SELECT episode_ids FROM acquire_downloads WHERE title_id = ? AND state IN ('downloading', 'importing')")
        .bind(title_id)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    rows.iter().any(|j| {
        let eps: Vec<i64> = serde_json::from_str(j).unwrap_or_default();
        eps.is_empty() || episode_ids.is_empty() || eps.iter().any(|e| episode_ids.contains(e))
    })
}

/// Was this release blocklisted for the title (by hash or by name)?
pub async fn blocklisted(state: &AppState, title_id: i64, r: &Release) -> bool {
    let norm = release::normalize(&r.title);
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM release_blocklist WHERE (title_id = ? OR title_id IS NULL) AND (norm = ? OR (hash IS NOT NULL AND hash = ?)))")
        .bind(title_id)
        .bind(norm)
        .bind(&r.infohash)
        .fetch_one(&state.db)
        .await
        .unwrap_or(false)
}

struct Row_ {
    id: i64,
    title_id: i64,
    episode_ids: Vec<i64>,
    release_title: String,
    indexer_id: Option<i64>,
    route: String,
    hash: Option<String>,
    stalled_since: Option<DateTime<Utc>>,
    failed_since: Option<DateTime<Utc>>,
    added_at: DateTime<Utc>,
}

fn time(v: Option<String>) -> Option<DateTime<Utc>> {
    v.and_then(|t| DateTime::parse_from_rfc3339(&t).ok()).map(|t| t.with_timezone(&Utc))
}

async fn set(state: &AppState, id: i64, sql: &str, binds: Vec<Value>) {
    let mut q = sqlx::query(sql);
    for b in binds {
        q = match b {
            Value::Null => q.bind(None::<String>),
            Value::String(s) => q.bind(s),
            Value::Number(n) => q.bind(n.as_f64().unwrap_or(0.0)),
            Value::Bool(b) => q.bind(b),
            other => q.bind(other.to_string()),
        };
    }
    let _ = q.bind(id).execute(&state.db).await;
}

/// Blocklists the release, removes the download, and searches again for
/// what it was for (straight away).
pub async fn give_up(state: &AppState, id: i64, reason: &str) -> anyhow::Result<()> {
    let r = sqlx::query("SELECT * FROM acquire_downloads WHERE id = ?").bind(id).fetch_one(&state.db).await?;
    let (title_id, eps, release_title, hash, route): (i64, String, String, Option<String>, String) = (r.get("title_id"), r.get("episode_ids"), r.get("release_title"), r.get("hash"), r.get("route"));
    let now = Utc::now().to_rfc3339();
    sqlx::query("INSERT INTO release_blocklist (title_id, episode_ids, release_title, norm, hash, indexer_id, reason, at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(title_id)
        .bind(&eps)
        .bind(&release_title)
        .bind(release::normalize(&release_title))
        .bind(&hash)
        .bind(r.get::<Option<i64>, _>("indexer_id"))
        .bind(reason)
        .bind(&now)
        .execute(&state.db)
        .await?;
    sqlx::query("UPDATE acquire_downloads SET state = 'failed', message = ?, updated_at = ? WHERE id = ?").bind(reason).bind(&now).bind(id).execute(&state.db).await?;
    // Out of the download client (files too).
    if let Some(h) = &hash {
        if route == "qbittorrent" {
            let _ = state.qbit.post_form(state, "torrents/delete", &[("hashes", h), ("deleteFiles", "true")]).await;
        } else {
            let key = crate::debrid::key(state);
            if let Ok(Some(transfer)) = sqlx::query_scalar::<_, Option<String>>("SELECT transfer_id FROM debrid_downloads WHERE hash = ? ORDER BY id DESC LIMIT 1").bind(h).fetch_optional(&state.db).await {
                if let Some(t) = transfer.filter(|_| !key.is_empty()) {
                    let _ = state.debrid.api.delete_transfer(&key, &t).await;
                }
                let _ = sqlx::query("UPDATE debrid_downloads SET state = 'failed', error = ? WHERE hash = ? AND state != 'completed'").bind(reason).bind(h).execute(&state.db).await;
            }
        }
    }
    state
        .events
        .emit(crate::events::EventInput::new("acquire.blocklisted", matinee_core::Level::Warning, "acquire", format!("Gave up on {release_title}: {reason}; looking for another")))
        .await;
    // One search for the same episodes, now.
    let ep_ids: Vec<i64> = serde_json::from_str(&eps).unwrap_or_default();
    let state = state.clone();
    tokio::spawn(async move {
        if let Ok(cat) = catalog::load(&state).await
            && let Err(e) = sync::search_one(&state, &cat, title_id, &ep_ids).await {
                tracing::warn!("re-search after giving up failed: {e:#}");
            }
    });
    Ok(())
}

/// Where a finished download is, and whether it's finished.
enum Status {
    Downloading { progress: f64, stalled: bool },
    Done { path: String },
    Failed(String),
    Gone,
}

async fn status(state: &AppState, row: &Row_) -> Status {
    let Some(hash) = &row.hash else { return Status::Failed("no info hash to follow".into()) };
    if row.route == "premiumize" {
        let r = sqlx::query("SELECT state, cloud_progress, done_bytes, total_bytes, dest, error FROM debrid_downloads WHERE hash = ? ORDER BY id DESC LIMIT 1").bind(hash).fetch_optional(&state.db).await.ok().flatten();
        let Some(r) = r else { return Status::Gone };
        let st: String = r.get("state");
        return match st.as_str() {
            "completed" => Status::Done { path: r.get("dest") },
            "failed" => Status::Failed(r.get::<Option<String>, _>("error").unwrap_or_else(|| "Premiumize failed".into())),
            "downloading" => {
                let (d, t): (i64, i64) = (r.get("done_bytes"), r.get("total_bytes"));
                Status::Downloading { progress: 0.5 + 0.5 * if t > 0 { d as f64 / t as f64 } else { 0.0 }, stalled: false }
            }
            // In Premiumize's cloud: nothing fetched yet counts as stalled
            // (no peers), so a dead release is given up like a stalled torrent.
            _ => {
                let p: f64 = r.get("cloud_progress");
                Status::Downloading { progress: 0.5 * p, stalled: p <= 0.0 }
            }
        };
    }
    let Ok(v) = state.qbit.get_json(state, "torrents/info", Some(&format!("hashes={hash}"))).await else {
        return Status::Downloading { progress: 0.0, stalled: false };
    };
    let Some(t) = v.as_array().and_then(|a| a.first()) else { return Status::Gone };
    let st = t.get("state").and_then(Value::as_str).unwrap_or_default();
    let progress = t.get("progress").and_then(Value::as_f64).unwrap_or(0.0);
    if progress >= 1.0 && !st.contains("checking") {
        let path = t.get("content_path").and_then(Value::as_str).unwrap_or_default();
        return Status::Done { path: crate::library::import::map_path(state, path) };
    }
    match st {
        "error" => Status::Failed("qBittorrent reported an error".into()),
        "missingFiles" => Status::Failed("missingFiles".into()),
        // No peers sending anything (qBittorrent's "stalled"), or no file list yet.
        "stalledDL" | "metaDL" => Status::Downloading { progress, stalled: true },
        _ => Status::Downloading { progress, stalled: false },
    }
}

/// The queue check, every minute.
pub async fn tick(state: &AppState) -> anyhow::Result<String> {
    let rows = sqlx::query("SELECT * FROM acquire_downloads WHERE state IN ('downloading', 'importing') ORDER BY id").fetch_all(&state.db).await?;
    if rows.is_empty() {
        return Ok("Nothing downloading".into());
    }
    let now = Utc::now();
    let mut cat: Option<catalog::Catalog> = None;
    let (mut imported, mut gave_up) = (0, 0);
    for r in rows {
        let row = Row_ {
            id: r.get("id"),
            title_id: r.get("title_id"),
            episode_ids: serde_json::from_str(&r.get::<String, _>("episode_ids")).unwrap_or_default(),
            release_title: r.get("release_title"),
            indexer_id: r.get("indexer_id"),
            route: r.get("route"),
            hash: r.get("hash"),
            stalled_since: time(r.get("stalled_since")),
            failed_since: time(r.get("failed_since")),
            added_at: time(r.get("added_at")).unwrap_or(now),
        };
        let _ = row.indexer_id;
        let stamp = now.to_rfc3339();
        match status(state, &row).await {
            Status::Downloading { progress, stalled } => {
                if stalled {
                    let since = row.stalled_since.unwrap_or(now);
                    if row.stalled_since.is_none() {
                        set(state, row.id, "UPDATE acquire_downloads SET progress = ?, stalled_since = ?, message = 'Stalled: no one is sending it', updated_at = ? WHERE id = ?", vec![progress.into(), stamp.clone().into(), stamp.clone().into()]).await;
                    } else if now - since >= if row.route == "premiumize" { PREMIUMIZE_STALLED_GRACE } else { STALLED_GRACE } {
                        give_up(state, row.id, if row.route == "premiumize" { "Premiumize fetched nothing for 30 minutes" } else { "Stalled for 10 minutes" }).await?;
                        gave_up += 1;
                    }
                } else {
                    set(state, row.id, "UPDATE acquire_downloads SET progress = ?, stalled_since = NULL, message = NULL, updated_at = ? WHERE id = ?", vec![progress.into(), stamp.into()]).await;
                }
            }
            Status::Gone => {
                // Removed from the client by hand (or never arrived).
                if now - row.added_at > TimeDelta::minutes(5) {
                    give_up(state, row.id, "The download disappeared from the download client").await?;
                    gave_up += 1;
                }
            }
            Status::Failed(why) => {
                if why == "missingFiles" {
                    set(state, row.id, "UPDATE acquire_downloads SET message = 'qBittorrent can''t find its files (drive unmounted?); waiting', updated_at = ? WHERE id = ?", vec![stamp.into()]).await;
                } else {
                    give_up(state, row.id, &why).await?;
                    gave_up += 1;
                }
            }
            Status::Done { path } => {
                if cat.is_none() {
                    cat = Some(catalog::load(state).await?);
                }
                let c = cat.as_ref().unwrap();
                // An episode still called "TBA" waits a little for its real name (Sonarr does too).
                let tba = row.episode_ids.iter().filter_map(|e| c.episodes.get(e)).any(|e| (e.name.trim().is_empty() || e.name.trim().eq_ignore_ascii_case("TBA")) && e.air_date.as_deref().is_some_and(|d| d >= (now - TimeDelta::days(2)).format("%Y-%m-%d").to_string().as_str()));
                if tba && now - row.added_at < TBA_WAIT {
                    set(state, row.id, "UPDATE acquire_downloads SET state = 'importing', progress = 1, path = ?, message = 'Waiting for the episode''s title', updated_at = ? WHERE id = ?", vec![path.into(), stamp.into()]).await;
                    continue;
                }
                match importer::plan(state, c, row.title_id, &row.episode_ids, &row.release_title, std::path::Path::new(&path)) {
                    Ok(plans) => match importer::apply(state, &plans, &row.release_title).await {
                        Ok(n) => {
                            if let Some(hash) = &row.hash {
                                let dests: Vec<String> = plans.iter().map(|p| p.dest.to_string_lossy().into_owned()).collect();
                                let kind = c.titles.get(&row.title_id).map(|t| t.kind.as_str()).unwrap_or("series");
                                let category = match kind {
                                    "movie" => "matinee-movies",
                                    "sports" => "matinee-sports",
                                    _ => "matinee-tv",
                                };
                                if let Err(e) = crate::retention::link_import(state, &dests, hash, &row.route, category, &path, &row.release_title).await {
                                    tracing::warn!("couldn't record where {} came from: {e:#}", row.release_title);
                                }
                            }
                            // Subtitles for the new files straight away (Bazarr reacted to Sonarr's import).
                            tokio::spawn(crate::subtitles::files::after_import(state.clone(), plans.iter().map(|p| p.dest.to_string_lossy().into_owned()).collect()));
                            set(state, row.id, "UPDATE acquire_downloads SET state = 'imported', progress = 1, path = ?, message = ?, imported_at = ?, updated_at = ? WHERE id = ?", vec![path.into(), format!("Imported {n} file{}", if n == 1 { "" } else { "s" }).into(), stamp.clone().into(), stamp.into()]).await;
                            imported += 1;
                            let title = c.titles.get(&row.title_id).map(|t| t.title.clone()).unwrap_or_default();
                            state.events.emit(crate::events::EventInput::new("acquire.imported", matinee_core::Level::Info, "acquire", format!("Imported {title}: {}", row.release_title))).await;
                            // The library changed: later rows see it.
                            cat = None;
                        }
                        Err(e) => {
                            // Disk trouble: retry next minute, within the grace period.
                            let first = row.failed_since.unwrap_or(now);
                            if now - first >= IMPORT_GRACE {
                                give_up(state, row.id, &format!("Couldn't import: {e:#}")).await?;
                                gave_up += 1;
                            } else {
                                set(state, row.id, "UPDATE acquire_downloads SET state = 'importing', failed_since = COALESCE(failed_since, ?), message = ?, updated_at = ? WHERE id = ?", vec![stamp.clone().into(), format!("{e:#}").into(), stamp.into()]).await;
                            }
                        }
                    },
                    Err(Problem::DeadMount(p)) => {
                        set(state, row.id, "UPDATE acquire_downloads SET state = 'importing', message = ?, updated_at = ? WHERE id = ?", vec![Problem::DeadMount(p).text().into(), stamp.into()]).await;
                    }
                    Err(p) if p.immediate() => {
                        give_up(state, row.id, &p.text()).await?;
                        gave_up += 1;
                    }
                    Err(p) => {
                        let first = row.failed_since.unwrap_or(now);
                        if now - first >= IMPORT_GRACE {
                            give_up(state, row.id, &p.text()).await?;
                            gave_up += 1;
                        } else {
                            set(state, row.id, "UPDATE acquire_downloads SET state = 'importing', progress = 1, path = ?, failed_since = COALESCE(failed_since, ?), message = ?, updated_at = ? WHERE id = ?", vec![path.into(), stamp.clone().into(), p.text().into(), stamp.into()]).await;
                        }
                    }
                }
            }
        }
    }
    Ok(format!("{imported} imported, {gave_up} replaced"))
}

async fn list(State(state): State<AppState>, _: Owner) -> AppResult<Json<Vec<QueueItem>>> {
    let rows = sqlx::query("SELECT d.*, t.title, t.poster FROM acquire_downloads d JOIN titles t ON t.id = d.title_id ORDER BY d.state IN ('downloading', 'importing') DESC, d.id DESC LIMIT 300").fetch_all(&state.db).await?;
    let mut out = Vec::new();
    for r in rows {
        let eps: Vec<i64> = serde_json::from_str(&r.get::<String, _>("episode_ids")).unwrap_or_default();
        let mut nums: Vec<(i64, i64)> = Vec::new();
        for e in &eps {
            if let Some(n) = sqlx::query_as::<_, (i64, i64)>("SELECT season, number FROM episodes WHERE id = ?").bind(e).fetch_optional(&state.db).await? {
                nums.push(n);
            }
        }
        nums.sort();
        out.push(QueueItem {
            id: r.get("id"),
            title_id: r.get("title_id"),
            title: r.get("title"),
            poster: r.get("poster"),
            what: super::what_of(&nums),
            release_title: r.get("release_title"),
            quality: r.get("quality"),
            route: r.get("route"),
            state: r.get("state"),
            progress: r.get("progress"),
            message: r.get("message"),
            added_at: r.get("added_at"),
            updated_at: r.get("updated_at"),
        });
    }
    Ok(Json(out))
}

async fn list_blocklist(State(state): State<AppState>, _: Owner) -> AppResult<Json<Vec<BlocklistEntry>>> {
    let rows = sqlx::query("SELECT b.*, t.title FROM release_blocklist b LEFT JOIN titles t ON t.id = b.title_id ORDER BY b.id DESC LIMIT 500").fetch_all(&state.db).await?;
    Ok(Json(
        rows.iter()
            .map(|r| BlocklistEntry { id: r.get("id"), title: r.get::<Option<String>, _>("title").unwrap_or_default(), release_title: r.get("release_title"), reason: r.get("reason"), at: r.get("at") })
            .collect(),
    ))
}

async fn unblock(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM release_blocklist WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}
