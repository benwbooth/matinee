//! The owner's own say over one title's episodes (Sonarr's per-episode
//! actions): search now, grab a release they picked, delete the file on the
//! drive. A grab goes through the same queue as Matinee's own (imported,
//! replacing the old file; stuck ones blocklisted and searched again).

use super::{catalog, engine, queue, sync};
use crate::auth::Owner;
use crate::error::{bad, AppResult};
use crate::indexers::release;
use crate::AppState;
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use chrono::Utc;
use matinee_core::SourceRef;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/acquire/search-now", post(search_now))
        .route("/api/acquire/grab", post(grab))
        .route("/api/acquire/delete-file", post(delete_file))
}

#[derive(Deserialize)]
struct Target {
    title_id: i64,
    #[serde(default)]
    episode_ids: Vec<i64>,
}

/// Searches every indexer for these episodes (or the movie) now and grabs
/// the best release if it's wanted: missing, or better than the file on the
/// drive by the profile.
async fn search_now(State(state): State<AppState>, _: Owner, Json(t): Json<Target>) -> AppResult<Json<Value>> {
    let cat = catalog::load(&state).await.map_err(|e| bad(format!("{e:#}")))?;
    // What's there before the search (for the panel: yours against theirs).
    let mine = match t.episode_ids.first() {
        Some(e) => cat.episodes.get(e).and_then(|e| cat.episode_file_decision(e)).map(|d| d.score),
        // A movie: its file's score.
        None => cat.titles.get(&t.title_id).and_then(|ti| cat.movie_file(t.title_id).and_then(|f| cat.file_decision(ti, f, ti.runtime))).map(|d| d.score),
    };
    let (picked, grabbed) = sync::search_one(&state, &cat, t.title_id, &t.episode_ids).await.map_err(|e| bad(format!("{e:#}")))?;
    // Everything found, judged against the file (the search's results are
    // cached, so this asks the indexers nothing new).
    let (_, found) = sync::explain(&state, &cat, t.title_id, &t.episode_ids).await.unwrap_or((None, Vec::new()));
    let message = match (picked, grabbed) {
        (_, g) if g > 0 => "Found a better release: downloading it.".to_owned(),
        (p, _) if p > 0 => "Found a release (not downloading: downloads are off for this kind).".to_owned(),
        _ if found.is_empty() => "No releases found for it.".to_owned(),
        _ if mine.is_some() => "Nothing better than what's on the drive.".to_owned(),
        _ => "Nothing acceptable found yet; Matinee keeps looking.".to_owned(),
    };
    // The one it took: the newest grab for these episodes.
    let eps = serde_json::to_string(&t.episode_ids).unwrap_or_else(|_| "[]".into());
    let took: Option<String> = if grabbed > 0 {
        sqlx::query_scalar("SELECT release_title FROM acquire_decisions WHERE title_id = ? AND episode_ids = ? AND action = 'grabbed' ORDER BY id DESC LIMIT 1").bind(t.title_id).bind(&eps).fetch_optional(&state.db).await?
    } else {
        None
    };
    let found: Vec<Value> = found.into_iter().take(12).map(|(title, score, accepted, rejections)| json!({ "title": title, "score": score, "accepted": accepted, "rejections": rejections })).collect();
    Ok(Json(json!({ "grabbed": grabbed, "message": message, "mine": mine, "took": took, "found": found })))
}

#[derive(Deserialize)]
struct GrabReq {
    title_id: i64,
    #[serde(default)]
    episode_ids: Vec<i64>,
    source: SourceRef,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    cached: bool,
}

/// Downloads the release the owner picked for these episodes, whatever the
/// profile would say, and imports it in place of what's there.
async fn grab(State(state): State<AppState>, _: Owner, Json(g): Json<GrabReq>) -> AppResult<Json<Value>> {
    let cat = catalog::load(&state).await.map_err(|e| bad(format!("{e:#}")))?;
    let t = cat.titles.get(&g.title_id).ok_or_else(|| bad("No such title."))?;
    if queue::busy(&state, g.title_id, &g.episode_ids).await {
        return Err(bad("Something is already downloading for this: wait for it, or remove it in Downloads."));
    }
    let kind = t.kind.clone();
    let c = engine::Candidate {
        title: g.source.title.clone(),
        size: g.size,
        kind: if kind == "movie" { "movie".into() } else { "series".into() },
        runtime: g.episode_ids.first().and_then(|e| cat.episodes.get(e)).and_then(|e| e.runtime).or(t.runtime),
        episodes: (!g.episode_ids.is_empty()).then(|| g.episode_ids.len() as i64),
        cached: g.cached,
        ..Default::default()
    };
    let (quality, score) = match cat.profile(t) {
        Some(p) => {
            let d = engine::decide(&cat.rules, p, &c, None);
            (d.quality, d.score)
        }
        None => (String::new(), 0),
    };
    let got = sync::grab(&state, &g.source, g.cached, &kind).await.map_err(|e| bad(format!("Couldn't start the download: {e:#}")))?;
    let eps = serde_json::to_string(&g.episode_ids).unwrap_or_else(|_| "[]".into());
    let decision: i64 = sqlx::query_scalar(
        "INSERT INTO acquire_decisions (at, title_id, episode_ids, via, action, reason, release_title, indexer_id, indexer, quality, score, cached, size, seeders, link, candidates, message)
         VALUES (?, ?, ?, 'manual', 'grabbed', 'picked', ?, ?, '', ?, ?, ?, ?, NULL, ?, 1, ?) RETURNING id",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(g.title_id)
    .bind(&eps)
    .bind(&g.source.title)
    .bind(g.source.indexer_id)
    .bind(&quality)
    .bind(score)
    .bind(g.cached)
    .bind(g.size as i64)
    .bind(serde_json::to_string(&g.source).unwrap_or_default())
    .bind(&got.message)
    .fetch_one(&state.db)
    .await?;
    queue::track(&state, decision, g.title_id, &g.episode_ids, &g.source.title, g.source.indexer_id, &quality, &got).await;
    Ok(Json(json!({ "message": format!("Downloading it ({}); it replaces what's on the drive when it's done.", if got.route == "premiumize" { "Premiumize" } else { "qBittorrent" }) })))
}

#[derive(Deserialize)]
struct DeleteReq {
    episode_id: Option<i64>,
    title_id: Option<i64>,
    /// Never grab this release again.
    #[serde(default)]
    blocklist: bool,
    /// Search for another release straight away.
    #[serde(default)]
    search: bool,
}

/// Deletes the file of an episode (or a movie) from the drive: into the
/// recycle bin when there is one. With `blocklist`, the release it came
/// from is never grabbed again; with `search`, another is looked for now.
async fn delete_file(State(state): State<AppState>, _: Owner, Json(d): Json<DeleteReq>) -> AppResult<Json<Value>> {
    let rows = match (d.episode_id, d.title_id) {
        (Some(e), _) => sqlx::query("SELECT id, title_id, path FROM media_files WHERE episode_id = ? AND present = 1").bind(e).fetch_all(&state.db).await?,
        (None, Some(t)) => sqlx::query("SELECT id, title_id, path FROM media_files WHERE title_id = ? AND episode_id IS NULL AND present = 1").bind(t).fetch_all(&state.db).await?,
        _ => return Err(bad("Say which episode or movie.")),
    };
    if rows.is_empty() {
        return Err(bad("There's no file on the drive for that."));
    }
    let mut title_id = 0;
    let mut blocked = Vec::new();
    for r in &rows {
        let (id, tid, path): (i64, i64, String) = (r.get("id"), r.get("title_id"), r.get("path"));
        title_id = tid;
        if d.blocklist {
            let from: Option<(String, Option<String>)> = sqlx::query_as("SELECT release, hash FROM file_downloads WHERE path = ? AND release IS NOT NULL AND release != '' ORDER BY at DESC LIMIT 1")
                .bind(&path)
                .fetch_optional(&state.db)
                .await?;
            let (name, hash) = from.unwrap_or_else(|| (std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), None));
            // Indexer-site prefixes ("www.UIndex.org    -    ") aren't part of the name.
            let name = name.rsplit("    -    ").next().unwrap_or(&name).trim().to_owned();
            if !name.is_empty() {
                let eps = serde_json::to_string(&d.episode_id.map(|e| vec![e]).unwrap_or_default()).unwrap_or_else(|_| "[]".into());
                sqlx::query("INSERT INTO release_blocklist (title_id, episode_ids, release_title, norm, hash, reason, at) VALUES (?, ?, ?, ?, ?, 'Deleted by the owner', ?)")
                    .bind(tid)
                    .bind(eps)
                    .bind(&name)
                    .bind(release::normalize(&name))
                    .bind(hash.map(|h| h.to_lowercase()))
                    .bind(Utc::now().to_rfc3339())
                    .execute(&state.db)
                    .await?;
                blocked.push(name);
            }
        }
        crate::retention::discard(&state, &path, "Deleted by the owner", false).await.map_err(|e| bad(format!("{e:#}")))?;
        sqlx::query("UPDATE media_files SET present = 0 WHERE id = ?").bind(id).execute(&state.db).await?;
        sqlx::query("UPDATE episodes SET file_path = NULL WHERE file_path = ?").bind(&path).execute(&state.db).await?;
        tracing::info!("deleted {path} (owner){}", if d.blocklist { ", release blocklisted" } else { "" });
    }
    let mut message = "Deleted.".to_owned();
    if !blocked.is_empty() {
        message.push_str(" That release won't be downloaded again.");
    }
    if d.search {
        let cat = catalog::load(&state).await.map_err(|e| bad(format!("{e:#}")))?;
        let eps: Vec<i64> = d.episode_id.into_iter().collect();
        let (_, grabbed) = sync::search_one(&state, &cat, title_id, &eps).await.map_err(|e| bad(format!("{e:#}")))?;
        message.push_str(if grabbed > 0 { " Found another release: downloading it." } else { " Nothing else found yet; it'll keep looking." });
    }
    Ok(Json(json!({ "message": message })))
}
