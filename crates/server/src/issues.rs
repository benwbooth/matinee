//! Problem reports: "no sound", "subtitles out of sync", "wrong episode".
//! Anyone who can see a title can report one (kids too); the owner and
//! approvers see them all, reply, and mark them fixed.

use crate::auth::User;
use crate::error::{bad, AppError, AppResult};
use crate::events::EventInput;
use crate::notify::{self, Payload};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use matinee_core::*;
use serde::Deserialize;
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/issues", get(list).post(create))
        .route("/api/issues/{id}", get(one_issue))
        .route("/api/issues/{id}/comments", post(comment))
        .route("/api/issues/{id}/resolve", post(resolve))
        .route("/api/issues/{id}/reopen", post(reopen))
}

pub async fn manages(state: &AppState, user: &User) -> AppResult<bool> {
    Ok(match user.role {
        Role::Owner => true,
        Role::Adult => sqlx::query_scalar::<_, bool>("SELECT can_approve FROM user_rules WHERE user_id = ?").bind(user.id).fetch_optional(&state.db).await?.unwrap_or(false),
        _ => false,
    })
}

const SELECT: &str = "SELECT i.*, t.title, t.poster, u.display_name AS created_by_name, e.season AS ep_season, e.number AS ep_number, e.name AS ep_name
    FROM issues i JOIN titles t ON t.id = i.title_id JOIN users u ON u.id = i.created_by LEFT JOIN episodes e ON e.id = i.episode_id";

async fn load(state: &AppState, id: i64) -> AppResult<Issue> {
    let r = sqlx::query(&format!("{SELECT} WHERE i.id = ?")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let mut issue = dto(&r);
    issue.comments = sqlx::query("SELECT c.*, u.display_name FROM issue_comments c JOIN users u ON u.id = c.user_id WHERE c.issue_id = ? ORDER BY c.id")
        .bind(id)
        .fetch_all(&state.db)
        .await?
        .iter()
        .map(|c| IssueComment { id: c.get("id"), user_name: c.get("display_name"), body: c.get("body"), created_at: c.get("created_at") })
        .collect();
    Ok(issue)
}

fn dto(r: &sqlx::sqlite::SqliteRow) -> Issue {
    Issue {
        id: r.get("id"),
        title_id: r.get("title_id"),
        title: r.get("title"),
        poster: r.get("poster"),
        episode_id: r.get("episode_id"),
        episode: r.get::<Option<i64>, _>("ep_season").map(|s| format!("S{s:02}E{:02} · {}", r.get::<Option<i64>, _>("ep_number").unwrap_or(0), r.get::<Option<String>, _>("ep_name").unwrap_or_default())),
        season: r.get("season"),
        kind: r.get("kind"),
        status: r.get("status"),
        created_by: r.get("created_by"),
        created_by_name: r.get("created_by_name"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
        comments: Vec::new(),
    }
}

fn kind_label(k: &str) -> &'static str {
    match k {
        "video" => "Picture",
        "audio" => "Sound",
        "subtitles" => "Subtitles",
        _ => "Something else",
    }
}

#[derive(Deserialize)]
struct ListQuery {
    #[serde(default)]
    status: String,
}

async fn list(State(state): State<AppState>, user: User, q: Query<ListQuery>) -> AppResult<Json<Vec<Issue>>> {
    let all = manages(&state, &user).await?;
    let mut filter = vec![if all { "1 = 1".to_owned() } else { format!("i.created_by = {}", user.id) }];
    match q.status.as_str() {
        "open" => filter.push("i.status = 'open'".into()),
        "resolved" => filter.push("i.status = 'resolved'".into()),
        _ => {}
    }
    let rows = sqlx::query(&format!("{SELECT} WHERE {} ORDER BY i.status = 'open' DESC, i.updated_at DESC LIMIT 300", filter.join(" AND "))).fetch_all(&state.db).await?;
    Ok(Json(rows.iter().map(dto).collect()))
}

async fn one_issue(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<Issue>> {
    let issue = load(&state, id).await?;
    if issue.created_by != user.id && !manages(&state, &user).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(issue))
}

async fn tell(state: &AppState, users: &[i64], event: &str, title: String, body: String, id: i64) {
    let base = state.settings.text("general.public_url").trim_end_matches('/').to_owned();
    notify::send(state, users, event, &Payload { title, body, url: format!("{base}/#issues"), tag: Some(format!("issue-{id}")), ..Default::default() }).await;
}

async fn managers(state: &AppState, except: i64) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT u.id FROM users u LEFT JOIN user_rules r ON r.user_id = u.id
         WHERE u.disabled = 0 AND u.id != ? AND (u.role = 'owner' OR (u.role = 'adult' AND COALESCE(r.can_approve, 0) = 1))",
    )
    .bind(except)
    .fetch_all(&state.db)
    .await?)
}

async fn create(State(state): State<AppState>, user: User, Json(n): Json<NewIssue>) -> AppResult<Json<Issue>> {
    let viewer = crate::family::viewer(&state, &user).await?;
    if !matches!(n.kind.as_str(), "video" | "audio" | "subtitles" | "other") {
        return Err(bad("Pick what's wrong: picture, sound, subtitles or something else."));
    }
    let desc: String = n.description.trim().chars().take(2000).collect();
    if desc.is_empty() {
        return Err(bad("Say a little about what's wrong."));
    }
    // Kids: only titles they can see.
    if let Some(f) = &viewer.filter {
        let ok: bool = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM titles t WHERE t.id = ? AND {f})")).bind(n.title_id).fetch_one(&state.db).await?;
        if !ok {
            return Err(AppError::NotFound);
        }
    }
    let now = crate::family::now_text();
    let id: i64 = sqlx::query_scalar("INSERT INTO issues (title_id, episode_id, season, kind, created_by, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id")
        .bind(n.title_id)
        .bind(n.episode_id)
        .bind(n.season)
        .bind(&n.kind)
        .bind(user.id)
        .bind(&now)
        .bind(&now)
        .fetch_one(&state.db)
        .await?;
    sqlx::query("INSERT INTO issue_comments (issue_id, user_id, body, created_at) VALUES (?, ?, ?, ?)").bind(id).bind(user.id).bind(&desc).bind(&now).execute(&state.db).await?;
    let issue = load(&state, id).await?;
    state.events.emit(EventInput::new("issue.created", Level::Warning, "issues", format!("{} reported a problem with {}: {}", issue.created_by_name, issue.title, kind_label(&issue.kind))).by(user.id)).await;
    let to = managers(&state, user.id).await?;
    tell(&state, &to, "issue_created", format!("{}: {} problem", issue.title, kind_label(&issue.kind)), format!("{} says: {desc}", issue.created_by_name), id).await;
    Ok(Json(issue))
}

#[derive(Deserialize)]
struct Body {
    body: String,
}

async fn comment(State(state): State<AppState>, user: User, Path(id): Path<i64>, Json(b): Json<Body>) -> AppResult<Json<Issue>> {
    let issue = load(&state, id).await?;
    let manager = manages(&state, &user).await?;
    if issue.created_by != user.id && !manager {
        return Err(AppError::NotFound);
    }
    let text: String = b.body.trim().chars().take(2000).collect();
    if text.is_empty() {
        return Err(bad("Write something first."));
    }
    let now = crate::family::now_text();
    sqlx::query("INSERT INTO issue_comments (issue_id, user_id, body, created_at) VALUES (?, ?, ?, ?)").bind(id).bind(user.id).bind(&text).bind(&now).execute(&state.db).await?;
    sqlx::query("UPDATE issues SET updated_at = ? WHERE id = ?").bind(&now).bind(id).execute(&state.db).await?;
    let who: String = sqlx::query_scalar("SELECT display_name FROM users WHERE id = ?").bind(user.id).fetch_one(&state.db).await?;
    let mut to = if manager { vec![issue.created_by] } else { managers(&state, user.id).await? };
    to.retain(|u| *u != user.id);
    tell(&state, &to, "issue_comment", format!("{}: reply from {who}", issue.title), text, id).await;
    Ok(Json(load(&state, id).await?))
}

async fn set_status(state: &AppState, user: &User, id: i64, status: &str) -> AppResult<Issue> {
    let issue = load(state, id).await?;
    let manager = manages(state, user).await?;
    // Managers resolve and reopen; whoever reported it may reopen.
    if !(manager || (status == "open" && issue.created_by == user.id)) {
        return Err(AppError::Forbidden);
    }
    sqlx::query("UPDATE issues SET status = ?, updated_at = ?, resolved_by = CASE WHEN ? = 'resolved' THEN ? ELSE NULL END WHERE id = ?")
        .bind(status)
        .bind(crate::family::now_text())
        .bind(status)
        .bind(user.id)
        .bind(id)
        .execute(&state.db)
        .await?;
    if status == "resolved" && issue.created_by != user.id {
        tell(state, &[issue.created_by], "issue_resolved", format!("{}: fixed", issue.title), format!("The {} problem you reported has been sorted out.", kind_label(&issue.kind).to_lowercase()), id).await;
    }
    load(state, id).await
}

async fn resolve(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<Issue>> {
    Ok(Json(set_status(&state, &user, id, "resolved").await?))
}

async fn reopen(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<Issue>> {
    Ok(Json(set_status(&state, &user, id, "open").await?))
}
