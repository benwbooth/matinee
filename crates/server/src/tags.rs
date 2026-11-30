//! Tags: one set of labels for the whole app. Later phases attach them to
//! titles, indexers, profiles, download routes, notifications and retention
//! rules; the janitor's `keep` tag becomes Keep mode.

use crate::AppState;
use crate::auth::{Owner, User};
use crate::error::{AppError, AppResult, bad};
use crate::events::EventInput;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, patch};
use axum::{Json, Router};
use chrono::Utc;
use matinee_core::{Level, Tag, TagInput};

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/tags", get(list).post(create)).route("/api/tags/{id}", patch(rename).delete(remove))
}

fn clean(input: TagInput) -> AppResult<(String, String)> {
    let name = input.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(bad("A tag name is 1 to 40 characters."));
    }
    let color = input.color.trim().to_owned();
    let hex = color.strip_prefix('#').unwrap_or("");
    if !color.is_empty() && !(hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())) {
        return Err(bad("Colors look like #f2a93b."));
    }
    Ok((name, color))
}

async fn list(State(state): State<AppState>, _user: User) -> AppResult<Json<Vec<Tag>>> {
    let rows: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT id, name, color FROM tags ORDER BY name COLLATE NOCASE").fetch_all(&state.db).await?;
    Ok(Json(rows.into_iter().map(|(id, name, color)| Tag { id, name, color }).collect()))
}

async fn create(State(state): State<AppState>, Owner(owner): Owner, Json(input): Json<TagInput>) -> AppResult<Json<Tag>> {
    let (name, color) = clean(input)?;
    let done = sqlx::query("INSERT INTO tags (name, color, created_at) VALUES (?, ?, ?) ON CONFLICT (name) DO NOTHING")
        .bind(&name)
        .bind(&color)
        .bind(Utc::now().to_rfc3339())
        .execute(&state.db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(bad(format!("There's already a tag called {name}.")));
    }
    state
        .events
        .emit(EventInput::new("tag.created", Level::Info, "tags", format!("Added tag {name}")).by(owner.id))
        .await;
    Ok(Json(Tag { id: done.last_insert_rowid(), name, color }))
}

async fn rename(
    State(state): State<AppState>,
    Owner(owner): Owner,
    Path(id): Path<i64>,
    Json(input): Json<TagInput>,
) -> AppResult<Json<Tag>> {
    let (name, color) = clean(input)?;
    let clash: Option<i64> = sqlx::query_scalar("SELECT id FROM tags WHERE name = ? AND id != ?")
        .bind(&name)
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    if clash.is_some() {
        return Err(bad(format!("There's already a tag called {name}.")));
    }
    let done = sqlx::query("UPDATE tags SET name = ?, color = ? WHERE id = ?")
        .bind(&name)
        .bind(&color)
        .bind(id)
        .execute(&state.db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    state
        .events
        .emit(EventInput::new("tag.changed", Level::Info, "tags", format!("Changed tag {name}")).by(owner.id))
        .await;
    Ok(Json(Tag { id, name, color }))
}

async fn remove(State(state): State<AppState>, Owner(owner): Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let name: Option<String> =
        sqlx::query_scalar("DELETE FROM tags WHERE id = ? RETURNING name").bind(id).fetch_optional(&state.db).await?;
    let name = name.ok_or(AppError::NotFound)?;
    state
        .events
        .emit(EventInput::new("tag.deleted", Level::Info, "tags", format!("Deleted tag {name}")).by(owner.id))
        .await;
    Ok(StatusCode::NO_CONTENT)
}
