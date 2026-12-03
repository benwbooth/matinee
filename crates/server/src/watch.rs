//! Watched marks by hand, and telling every device of a person's when their
//! resume points or watched marks change.
//!
//! Each person has a change counter (in memory). `GET /api/watch/changes?since=N`
//! answers at once when the counter isn't N (any change, or the server
//! restarted), else waits up to 50 s for one: a long poll the web app and the
//! desktop app both keep open, so Continue Watching, watched ticks and resume
//! points on one device follow what happened on another within a second.

use crate::AppState;
use crate::auth::User;
use crate::error::{AppError, AppResult, bad};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;

#[derive(Clone)]
pub struct WatchFeed {
    revs: Arc<Mutex<HashMap<i64, u64>>>,
    tx: broadcast::Sender<i64>,
    /// Counters start from the boot time, so a client's old `since` never
    /// matches after a restart.
    base: u64,
}

impl Default for WatchFeed {
    fn default() -> WatchFeed {
        WatchFeed { revs: Arc::default(), tx: broadcast::channel(256).0, base: Utc::now().timestamp_millis() as u64 }
    }
}

impl WatchFeed {
    pub fn rev(&self, user_id: i64) -> u64 {
        self.base + self.revs.lock().unwrap().get(&user_id).copied().unwrap_or(0)
    }

    /// Something of this person's changed: wake their devices.
    pub fn bump(&self, user_id: i64) {
        *self.revs.lock().unwrap().entry(user_id).or_default() += 1;
        let _ = self.tx.send(user_id);
    }

    /// Everyone's (a library import may have brought watch state in).
    pub fn bump_all(&self) {
        let users: Vec<i64> = {
            let mut revs = self.revs.lock().unwrap();
            revs.values_mut().for_each(|r| *r += 1);
            revs.keys().copied().collect()
        };
        for u in users {
            let _ = self.tx.send(u);
        }
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/watch/changes", get(changes)).route("/api/watched", post(mark))
}

#[derive(Deserialize)]
struct Since {
    since: Option<u64>,
}

async fn changes(State(state): State<AppState>, user: User, Query(q): Query<Since>) -> Json<serde_json::Value> {
    let feed = &state.watch;
    // Subscribe before reading, so a change in between isn't missed.
    let mut rx = feed.tx.subscribe();
    let now = feed.rev(user.id);
    if q.since != Some(now) {
        return Json(serde_json::json!({ "rev": now }));
    }
    let wait = async {
        loop {
            match rx.recv().await {
                Ok(u) if u == user.id => return,
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(_)) => return,
                Err(broadcast::error::RecvError::Closed) => std::future::pending::<()>().await,
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(50), wait).await;
    Json(serde_json::json!({ "rev": feed.rev(user.id) }))
}

/// Mark watched or not by hand: a movie, an episode, a season of a show
/// (`title_id` + `season`), or a whole show (`title_id` alone: every episode
/// outside the specials). `up_to` with an `episode_id` also marks every
/// earlier episode of the show (catching up on where you are).
#[derive(Deserialize)]
pub struct MarkRequest {
    pub title_id: Option<i64>,
    pub episode_id: Option<i64>,
    pub season: Option<i64>,
    pub played: bool,
    #[serde(default)]
    pub up_to: bool,
}

async fn mark(State(state): State<AppState>, user: User, Json(r): Json<MarkRequest>) -> AppResult<StatusCode> {
    if !user.tracked() {
        return Err(bad("Incognito is on on this device: turn it off to mark things watched."));
    }
    let n = mark_watched(&state, user.id, &r).await?;
    if n == 0 {
        return Err(AppError::NotFound);
    }
    state.watch.bump(user.id);
    Ok(StatusCode::NO_CONTENT)
}

/// Returns how many movies/episodes were touched.
pub async fn mark_watched(state: &AppState, user_id: i64, r: &MarkRequest) -> AppResult<u64> {
    let now = Utc::now().to_rfc3339();
    // Movie (or a show's own row when it has no episodes — not used).
    let episodes: Vec<i64> = match (r.episode_id, r.title_id, r.season) {
        (Some(e), _, _) if r.up_to => {
            sqlx::query_scalar(
                "SELECT e2.id FROM episodes e JOIN episodes e2 ON e2.title_id = e.title_id
                 WHERE e.id = ? AND e2.season > 0 AND (e2.season * 10000 + e2.number) <= (e.season * 10000 + e.number)",
            )
            .bind(e)
            .fetch_all(&state.db)
            .await?
        }
        (Some(e), _, _) => sqlx::query_scalar("SELECT id FROM episodes WHERE id = ?").bind(e).fetch_all(&state.db).await?,
        (None, Some(t), Some(s)) => sqlx::query_scalar("SELECT id FROM episodes WHERE title_id = ? AND season = ?").bind(t).bind(s).fetch_all(&state.db).await?,
        (None, Some(t), None) => {
            let kind: Option<String> = sqlx::query_scalar("SELECT kind FROM titles WHERE id = ?").bind(t).fetch_optional(&state.db).await?;
            match kind.as_deref() {
                None => return Ok(0),
                Some("movie") => {
                    set_one(state, user_id, Some(t), None, r.played, &now).await?;
                    return Ok(1);
                }
                Some(_) => sqlx::query_scalar("SELECT id FROM episodes WHERE title_id = ? AND season > 0").bind(t).fetch_all(&state.db).await?,
            }
        }
        _ => return Err(bad("Say which movie, episode, season or show.")),
    };
    let mut tx = state.db.begin().await?;
    for e in &episodes {
        set_one_in(&mut tx, user_id, None, Some(*e), r.played, &now).await?;
    }
    tx.commit().await?;
    Ok(episodes.len() as u64)
}

async fn set_one(state: &AppState, user_id: i64, t: Option<i64>, e: Option<i64>, played: bool, now: &str) -> AppResult<()> {
    let mut c = state.db.acquire().await?;
    set_one_in(&mut c, user_id, t, e, played, now).await
}

async fn set_one_in(c: &mut sqlx::SqliteConnection, user_id: i64, t: Option<i64>, e: Option<i64>, played: bool, now: &str) -> AppResult<()> {
    let conflict = if t.is_some() { "(user_id, title_id) WHERE title_id IS NOT NULL" } else { "(user_id, episode_id) WHERE episode_id IS NOT NULL" };
    if played {
        // Watched: no resume point; counts as a play only if it wasn't already watched.
        sqlx::query(&format!(
            "INSERT INTO watch_state (user_id, title_id, episode_id, played, position, play_count, last_played) VALUES (?, ?, ?, 1, 0, 1, ?)
             ON CONFLICT {conflict} DO UPDATE SET play_count = MAX(watch_state.play_count, 1), played = 1, position = 0,
                last_played = CASE WHEN watch_state.played = 1 THEN watch_state.last_played ELSE excluded.last_played END"
        ))
        .bind(user_id)
        .bind(t)
        .bind(e)
        .bind(now)
        .execute(&mut *c)
        .await?;
    } else {
        // Not watched: also forgets the resume point (start over).
        sqlx::query(&format!("UPDATE watch_state SET played = 0, position = 0 WHERE user_id = ? AND {}", if t.is_some() { "title_id = ?" } else { "episode_id = ?" }))
            .bind(user_id)
            .bind(t.or(e))
            .execute(&mut *c)
            .await?;
    }
    Ok(())
}
