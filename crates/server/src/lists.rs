//! Watchlist (anyone's own) and blocklist (owner): titles in the library or
//! found by Discover / lookup. Blocklisted titles can't be requested, and kids
//! never see them.

use crate::auth::{Owner, User};
use crate::error::{bad, AppError, AppResult};
use crate::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Json, Router};
use matinee_core::*;
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/watchlist", get(list_watch).post(add_watch))
        .route("/api/watchlist/{id}", delete(remove_watch))
        .route("/api/watchlist/title/{title_id}", delete(remove_watch_title))
        .route("/api/blocklist", get(list_block).post(add_block))
        .route("/api/blocklist/{id}", delete(remove_block))
}

fn entry(r: &sqlx::sqlite::SqliteRow) -> ListEntry {
    ListEntry {
        id: r.get("id"),
        kind: r.get("kind"),
        title_id: r.get("title_id"),
        tmdb_id: r.get("tmdb_id"),
        tvdb_id: r.get("tvdb_id"),
        imdb_id: r.get("imdb_id"),
        name: r.get("name"),
        year: r.get("year"),
        poster: r.get("poster"),
        reason: r.try_get("reason").unwrap_or_default(),
        added_by: r.try_get("added_by_name").ok(),
        added_at: r.get("added_at"),
    }
}

/// Fills in name/year/poster/ids from the catalog when it's a library title.
async fn complete(state: &AppState, mut e: ListEntry) -> AppResult<ListEntry> {
    if let Some(t) = e.title_id {
        let r = sqlx::query("SELECT kind, title, year, poster FROM titles WHERE id = ?").bind(t).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
        e.kind = if r.get::<String, _>("kind") == "movie" { "movie".into() } else { "series".into() };
        e.name = r.get("title");
        e.year = r.get("year");
        e.poster = e.poster.or(r.get("poster"));
        for (k, v) in sqlx::query_as::<_, (String, String)>("SELECT kind, value FROM external_ids WHERE title_id = ?").bind(t).fetch_all(&state.db).await? {
            match k.as_str() {
                "tmdb" => e.tmdb_id = e.tmdb_id.or(v.parse().ok()),
                "tvdb" => e.tvdb_id = e.tvdb_id.or(v.parse().ok()),
                "imdb" => e.imdb_id = e.imdb_id.or(Some(v)),
                _ => {}
            }
        }
    } else {
        // Found by Discover: maybe it's in the library after all.
        for (k, v) in [("tmdb", e.tmdb_id.map(|x| x.to_string())), ("imdb", e.imdb_id.clone()), ("tvdb", e.tvdb_id.map(|x| x.to_string()))] {
            if let (None, Some(v)) = (e.title_id, v) {
                e.title_id = sqlx::query_scalar("SELECT title_id FROM external_ids WHERE kind = ? AND value = ? LIMIT 1").bind(k).bind(v).fetch_optional(&state.db).await?;
            }
        }
    }
    if !matches!(e.kind.as_str(), "movie" | "series") || e.name.trim().is_empty() {
        return Err(bad("Say which title."));
    }
    Ok(e)
}

/// Someone's watchlist as Discover items (for the row and the page).
pub async fn watchlist_items(state: &AppState, uid: i64) -> AppResult<Vec<DiscoverItem>> {
    // Imported entries (Seerr) come without poster/year: borrow them from the
    // library or from a request for the same title.
    let rows = sqlx::query(
        "SELECT w.kind, w.name, w.tmdb_id, w.tvdb_id, w.imdb_id, w.title_id,
                COALESCE(w.year, t.year, (SELECT r.year FROM requests r WHERE r.tmdb_id = w.tmdb_id AND r.year IS NOT NULL LIMIT 1)) AS year,
                COALESCE(w.poster, t.poster, (SELECT r.poster FROM requests r WHERE r.tmdb_id = w.tmdb_id AND r.poster IS NOT NULL LIMIT 1)) AS poster
         FROM watchlist w LEFT JOIN titles t ON t.id = w.title_id WHERE w.user_id = ? ORDER BY w.added_at DESC",
    )
    .bind(uid)
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| DiscoverItem {
            kind: r.get("kind"),
            name: r.get("name"),
            year: r.get("year"),
            poster: r.get("poster"),
            tmdb_id: r.get("tmdb_id"),
            tvdb_id: r.get("tvdb_id"),
            imdb_id: r.get("imdb_id"),
            title_id: r.get("title_id"),
            ..Default::default()
        })
        .collect())
}

async fn list_watch(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<ListEntry>>> {
    let rows = sqlx::query("SELECT * FROM watchlist WHERE user_id = ? ORDER BY added_at DESC").bind(user.id).fetch_all(&state.db).await?;
    Ok(Json(rows.iter().map(entry).collect()))
}

async fn add_watch(State(state): State<AppState>, user: User, Json(e): Json<ListEntry>) -> AppResult<Json<ListEntry>> {
    crate::family::viewer(&state, &user).await?;
    let e = complete(&state, e).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO watchlist (user_id, title_id, kind, tmdb_id, tvdb_id, imdb_id, name, year, poster, added_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT DO UPDATE SET added_at = added_at RETURNING id",
    )
    .bind(user.id)
    .bind(e.title_id)
    .bind(&e.kind)
    .bind(e.tmdb_id)
    .bind(e.tvdb_id)
    .bind(&e.imdb_id)
    .bind(e.name.trim())
    .bind(e.year)
    .bind(&e.poster)
    .bind(crate::family::now_text())
    .fetch_one(&state.db)
    .await?;
    let r = sqlx::query("SELECT * FROM watchlist WHERE id = ?").bind(id).fetch_one(&state.db).await?;
    Ok(Json(entry(&r)))
}

async fn remove_watch(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM watchlist WHERE id = ? AND user_id = ?").bind(id).bind(user.id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_watch_title(State(state): State<AppState>, user: User, Path(title_id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM watchlist WHERE title_id = ? AND user_id = ?").bind(title_id).bind(user.id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_block(State(state): State<AppState>, _: Owner) -> AppResult<Json<Vec<ListEntry>>> {
    let rows = sqlx::query("SELECT b.*, u.display_name AS added_by_name FROM blocklist b LEFT JOIN users u ON u.id = b.added_by ORDER BY b.added_at DESC").fetch_all(&state.db).await?;
    Ok(Json(rows.iter().map(entry).collect()))
}

async fn add_block(State(state): State<AppState>, Owner(owner): Owner, Json(e): Json<ListEntry>) -> AppResult<Json<ListEntry>> {
    let e = complete(&state, e).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO blocklist (kind, title_id, tmdb_id, tvdb_id, imdb_id, name, year, poster, reason, added_by, added_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(&e.kind)
    .bind(e.title_id)
    .bind(e.tmdb_id)
    .bind(e.tvdb_id)
    .bind(&e.imdb_id)
    .bind(e.name.trim())
    .bind(e.year)
    .bind(&e.poster)
    .bind(e.reason.trim())
    .bind(owner.id)
    .bind(crate::family::now_text())
    .fetch_one(&state.db)
    .await?;
    // Waiting requests for it go nowhere now.
    sqlx::query(
        "UPDATE requests SET status = 'denied', reason = 'Blocked', decided_by = ?, decided_at = ? WHERE status = 'pending'
         AND ((title_id IS NOT NULL AND title_id = ?) OR (tmdb_id IS NOT NULL AND tmdb_id = ?) OR (imdb_id IS NOT NULL AND imdb_id = ?))",
    )
    .bind(owner.id)
    .bind(crate::family::now_text())
    .bind(e.title_id)
    .bind(e.tmdb_id)
    .bind(&e.imdb_id)
    .execute(&state.db)
    .await?;
    state.events.emit(crate::events::EventInput::new("blocklist.added", Level::Info, "requests", format!("Blocked {}", e.name)).by(owner.id)).await;
    let r = sqlx::query("SELECT b.*, u.display_name AS added_by_name FROM blocklist b LEFT JOIN users u ON u.id = b.added_by WHERE b.id = ?").bind(id).fetch_one(&state.db).await?;
    Ok(Json(entry(&r)))
}

async fn remove_block(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM blocklist WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Is this blocked? (title, or TMDB/IMDb id)
pub async fn is_blocked(state: &AppState, title_id: Option<i64>, tmdb: Option<i64>, imdb: Option<&str>) -> AppResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM blocklist b WHERE (b.title_id IS NOT NULL AND b.title_id = ?) OR (b.tmdb_id IS NOT NULL AND b.tmdb_id = ?) OR (b.imdb_id IS NOT NULL AND b.imdb_id = ?))",
    )
    .bind(title_id)
    .bind(tmdb)
    .bind(imdb)
    .fetch_one(&state.db)
    .await?)
}
