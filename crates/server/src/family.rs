//! Family mode: what a kid may see and play (rules + approvals), viewing
//! hours, and the parent's controls. Applied on every path that shows or
//! plays something: the library queries take a [`Viewer`], playback calls
//! [`check_play`].

use crate::auth::{Owner, User};
use crate::error::{bad, AppError, AppResult};
use crate::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{Datelike, Local, NaiveTime, Utc};
use matinee_core::*;
use serde_json::Value;
use sqlx::Row;

/// Timestamps as stored for comparisons in SQL.
pub fn now_text() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Who's looking, and (for kids) the SQL condition on `t` (a titles row) that
/// says a title is allowed.
pub struct Viewer {
    pub id: i64,
    pub kid: bool,
    pub filter: Option<String>,
    pub show_locked: bool,
}

/// The allowed-title condition for a kid: approved for them (or all kids, or
/// the sibling they inherit from), or within their auto-allow rules.
pub fn allowed_sql(uid: i64) -> String {
    format!(
        "(NOT EXISTS (SELECT 1 FROM blocklist bl WHERE bl.title_id = t.id) AND (EXISTS (SELECT 1 FROM grants g WHERE g.title_id = t.id
              AND (g.user_id = {uid} OR g.user_id IS NULL OR g.user_id = (SELECT inherit_from FROM user_rules WHERE user_id = {uid}))
              AND (g.until IS NULL OR g.until > strftime('%Y-%m-%dT%H:%M:%SZ', 'now')))
          OR EXISTS (SELECT 1 FROM user_rules r WHERE r.user_id = {uid} AND r.max_age IS NOT NULL
              AND ((t.age IS NOT NULL AND t.age <= r.max_age) OR (t.age IS NULL AND r.allow_unrated = 1))
              AND NOT EXISTS (SELECT 1 FROM json_each(t.genres) tg, json_each(r.blocked_genres) b WHERE tg.value = b.value)
              AND (json_array_length(r.allowed_genres) = 0
                   OR EXISTS (SELECT 1 FROM json_each(t.genres) tg, json_each(r.allowed_genres) a WHERE tg.value = a.value)))))"
    )
}

pub async fn viewer(state: &AppState, user: &User) -> AppResult<Viewer> {
    match user.role {
        Role::Guest => Err(AppError::Forbidden),
        Role::Kid => {
            let show_locked: bool = sqlx::query_scalar("SELECT show_locked FROM user_rules WHERE user_id = ?").bind(user.id).fetch_optional(&state.db).await?.unwrap_or(true);
            Ok(Viewer { id: user.id, kid: true, filter: Some(allowed_sql(user.id)), show_locked })
        }
        _ => Ok(Viewer { id: user.id, kid: false, filter: None, show_locked: false }),
    }
}

impl Viewer {
    /// SQL that's 1 when card `c` is locked for this viewer.
    pub fn locked_expr(&self) -> String {
        match &self.filter {
            Some(f) => format!("(c.id NOT IN (SELECT t.id FROM titles t WHERE {f}))"),
            None => "0".into(),
        }
    }
}

/// May this person play this title (and season)? Kids: approved or within
/// their rules, and inside their viewing hours.
pub async fn check_play(state: &AppState, user: &User, title_id: Option<i64>, episode_id: Option<i64>) -> AppResult<()> {
    match user.role {
        Role::Guest => return Err(AppError::Forbidden),
        Role::Kid => {}
        _ => return Ok(()),
    }
    let (title, season) = match (episode_id, title_id) {
        (Some(e), _) => {
            let r = sqlx::query("SELECT title_id, season FROM episodes WHERE id = ?").bind(e).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
            (r.get::<i64, _>("title_id"), Some(r.get::<i64, _>("season")))
        }
        (None, Some(t)) => (t, None),
        _ => return Err(AppError::Forbidden),
    };
    let uid = user.id;
    // By rules, or a whole-title grant, or a grant for this season.
    let by_rules: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM user_rules r, titles t WHERE t.id = ? AND r.user_id = {uid} AND r.max_age IS NOT NULL
             AND ((t.age IS NOT NULL AND t.age <= r.max_age) OR (t.age IS NULL AND r.allow_unrated = 1))
             AND NOT EXISTS (SELECT 1 FROM json_each(t.genres) tg, json_each(r.blocked_genres) b WHERE tg.value = b.value)
             AND (json_array_length(r.allowed_genres) = 0 OR EXISTS (SELECT 1 FROM json_each(t.genres) tg, json_each(r.allowed_genres) a WHERE tg.value = a.value)))"
    ))
    .bind(title)
    .fetch_one(&state.db)
    .await?;
    let granted: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM grants g WHERE g.title_id = ?
             AND (g.user_id = {uid} OR g.user_id IS NULL OR g.user_id = (SELECT inherit_from FROM user_rules WHERE user_id = {uid}))
             AND (g.until IS NULL OR g.until > strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
             AND (g.season IS NULL OR g.season = ?))"
    ))
    .bind(title)
    .bind(season)
    .fetch_one(&state.db)
    .await?;
    if crate::lists::is_blocked(state, Some(title), None, None).await? {
        return Err(AppError::NotFound);
    }
    if !by_rules && !granted {
        return Err(bad("Ask a grown-up first: press Request on this one."));
    }
    if !in_hours(state, uid).await? {
        return Err(bad("It's outside your viewing hours right now."));
    }
    Ok(())
}

/// Inside the kid's viewing hours (any time when none are set).
pub async fn in_hours(state: &AppState, uid: i64) -> AppResult<bool> {
    let hours: Option<String> = sqlx::query_scalar("SELECT hours FROM user_rules WHERE user_id = ?").bind(uid).fetch_optional(&state.db).await?;
    let v: Value = hours.and_then(|h| serde_json::from_str(&h).ok()).unwrap_or(Value::Null);
    Ok(hours_allow(&v, Local::now().naive_local()))
}

/// `{"weekday": ["07:00","20:00"], "weekend": ["08:00","21:00"]}`; a missing
/// entry means any time that day. Windows may cross midnight ("18:00"-"01:00").
pub fn hours_allow(v: &Value, now: chrono::NaiveDateTime) -> bool {
    let weekend = matches!(now.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun);
    let Some(w) = v.get(if weekend { "weekend" } else { "weekday" }).and_then(Value::as_array) else { return true };
    let t = |i: usize| w.get(i).and_then(Value::as_str).and_then(|s| NaiveTime::parse_from_str(s, "%H:%M").ok());
    let (Some(from), Some(to)) = (t(0), t(1)) else { return true };
    let now = now.time();
    if from <= to { now >= from && now < to } else { now >= from || now < to }
}

// ---------- Parent's controls (owner) ----------

async fn rules_dto(state: &AppState, uid: i64) -> AppResult<FamilyRules> {
    let r = sqlx::query("SELECT * FROM user_rules WHERE user_id = ?").bind(uid).fetch_optional(&state.db).await?;
    let list = |r: &sqlx::sqlite::SqliteRow, k: &str| serde_json::from_str::<Vec<String>>(&r.get::<String, _>(k)).unwrap_or_default();
    Ok(match r {
        Some(r) => FamilyRules {
            user_id: uid,
            max_age: r.get("max_age"),
            allow_unrated: r.get("allow_unrated"),
            allowed_genres: list(&r, "allowed_genres"),
            blocked_genres: list(&r, "blocked_genres"),
            inherit_from: r.get("inherit_from"),
            show_locked: r.get("show_locked"),
            hours: serde_json::from_str(&r.get::<String, _>("hours")).unwrap_or_default(),
            weekly_requests: r.get("weekly_requests"),
            auto_approve: r.get("auto_approve"),
            can_approve: r.get("can_approve"),
            movie_limit: r.get("movie_limit"),
            season_limit: r.get("season_limit"),
            quota_days: r.get("quota_days"),
        },
        None => FamilyRules { user_id: uid, show_locked: true, ..Default::default() },
    })
}

async fn get_rules(State(state): State<AppState>, _: Owner, Path(uid): Path<i64>) -> AppResult<Json<FamilyRules>> {
    Ok(Json(rules_dto(&state, uid).await?))
}

async fn put_rules(State(state): State<AppState>, Owner(owner): Owner, Path(uid): Path<i64>, Json(r): Json<FamilyRules>) -> AppResult<Json<FamilyRules>> {
    let check_time = |s: &str| NaiveTime::parse_from_str(s, "%H:%M").is_ok();
    for (_, w) in &r.hours {
        if w.len() != 2 || !w.iter().all(|t| check_time(t)) {
            return Err(bad("Viewing hours look like 07:00 to 20:00."));
        }
    }
    if r.inherit_from == Some(uid) {
        return Err(bad("Someone can't inherit from themselves."));
    }
    sqlx::query(
        "INSERT INTO user_rules (user_id, max_age, allow_unrated, allowed_genres, blocked_genres, inherit_from, show_locked, hours, weekly_requests, auto_approve, can_approve, movie_limit, season_limit, quota_days)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET max_age = excluded.max_age, allow_unrated = excluded.allow_unrated, allowed_genres = excluded.allowed_genres,
            blocked_genres = excluded.blocked_genres, inherit_from = excluded.inherit_from, show_locked = excluded.show_locked, hours = excluded.hours,
            weekly_requests = excluded.weekly_requests, auto_approve = excluded.auto_approve, can_approve = excluded.can_approve,
            movie_limit = excluded.movie_limit, season_limit = excluded.season_limit, quota_days = excluded.quota_days",
    )
    .bind(uid)
    .bind(r.max_age)
    .bind(r.allow_unrated)
    .bind(serde_json::to_string(&r.allowed_genres).map_err(anyhow::Error::from)?)
    .bind(serde_json::to_string(&r.blocked_genres).map_err(anyhow::Error::from)?)
    .bind(r.inherit_from)
    .bind(r.show_locked)
    .bind(serde_json::to_string(&r.hours).map_err(anyhow::Error::from)?)
    .bind(r.weekly_requests)
    .bind(r.auto_approve)
    .bind(r.can_approve)
    .bind(r.movie_limit)
    .bind(r.season_limit)
    .bind(r.quota_days)
    .execute(&state.db)
    .await?;
    let name: String = sqlx::query_scalar("SELECT display_name FROM users WHERE id = ?").bind(uid).fetch_one(&state.db).await?;
    state.events.emit(crate::events::EventInput::new("family.rules", Level::Info, "family", format!("Changed {name}'s family rules")).by(owner.id)).await;
    Ok(Json(rules_dto(&state, uid).await?))
}

async fn list_grants(State(state): State<AppState>, _: Owner, Path(uid): Path<i64>) -> AppResult<Json<Vec<Grant>>> {
    let rows = sqlx::query(
        "SELECT g.*, t.title, t.poster FROM grants g JOIN titles t ON t.id = g.title_id
         WHERE (g.user_id = ? OR g.user_id IS NULL) AND (g.until IS NULL OR g.until > ?) ORDER BY g.granted_at DESC",
    )
    .bind(uid)
    .bind(now_text())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows.iter().map(grant_dto).collect()))
}

fn grant_dto(r: &sqlx::sqlite::SqliteRow) -> Grant {
    Grant {
        id: r.get("id"),
        user_id: r.get("user_id"),
        title_id: r.get("title_id"),
        title: r.get("title"),
        poster: r.get("poster"),
        season: r.get("season"),
        until: r.get("until"),
        granted_at: r.get("granted_at"),
    }
}

/// Allow a title for a kid (or every kid), optionally for a while.
pub async fn grant(state: &AppState, by: i64, user_id: Option<i64>, title_id: i64, season: Option<i64>, hours: Option<i64>, request_id: Option<i64>) -> AppResult<()> {
    let until = hours.map(|h| (Utc::now() + chrono::TimeDelta::hours(h)).format("%Y-%m-%dT%H:%M:%SZ").to_string());
    sqlx::query("INSERT INTO grants (user_id, title_id, season, until, granted_by, granted_at, request_id) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(user_id)
        .bind(title_id)
        .bind(season)
        .bind(until)
        .bind(by)
        .bind(now_text())
        .bind(request_id)
        .execute(&state.db)
        .await?;
    Ok(())
}

async fn add_grant(State(state): State<AppState>, Owner(owner): Owner, Json(g): Json<GrantRequest>) -> AppResult<StatusCode> {
    grant(&state, owner.id, g.user_id, g.title_id, g.season, g.hours, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_grant(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM grants WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// What someone watched lately (the parent's activity page).
async fn activity(State(state): State<AppState>, _: Owner, Path(uid): Path<i64>) -> AppResult<Json<Vec<PlayRecord>>> {
    Ok(Json(plays_of(&state, uid).await?))
}

/// Your own history (newest first).
async fn my_history(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<PlayRecord>>> {
    Ok(Json(plays_of(&state, user.id).await?))
}

/// Clearing history: grown-ups only (a parent's activity page relies on a kid's).
fn may_clear(user: &User) -> AppResult<()> {
    if crate::auth::User::may_go_private(user.role) { Ok(()) } else { Err(AppError::Forbidden) }
}

/// Removes one play from your history, and its resume point if unfinished
/// (so it leaves Continue Watching too). Watched marks stay.
async fn forget_play(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<StatusCode> {
    may_clear(&user)?;
    let row: Option<(Option<i64>, Option<i64>)> = sqlx::query_as("SELECT title_id, episode_id FROM plays WHERE id = ? AND user_id = ?").bind(id).bind(user.id).fetch_optional(&state.db).await?;
    let Some((title_id, episode_id)) = row else { return Err(AppError::NotFound) };
    sqlx::query("DELETE FROM plays WHERE id = ? AND user_id = ?").bind(id).bind(user.id).execute(&state.db).await?;
    sqlx::query("UPDATE watch_state SET position = 0 WHERE user_id = ? AND ((? IS NOT NULL AND episode_id = ?) OR (? IS NULL AND title_id = ? AND episode_id IS NULL))")
        .bind(user.id)
        .bind(episode_id)
        .bind(episode_id)
        .bind(episode_id)
        .bind(title_id)
        .execute(&state.db)
        .await?;
    state.watch.bump(user.id);
    Ok(StatusCode::NO_CONTENT)
}

/// Clears your whole history and Continue Watching. Watched marks stay.
async fn clear_history(State(state): State<AppState>, user: User) -> AppResult<StatusCode> {
    may_clear(&user)?;
    sqlx::query("DELETE FROM plays WHERE user_id = ?").bind(user.id).execute(&state.db).await?;
    sqlx::query("UPDATE watch_state SET position = 0 WHERE user_id = ?").bind(user.id).execute(&state.db).await?;
    state.watch.bump(user.id);
    Ok(StatusCode::NO_CONTENT)
}

async fn plays_of(state: &AppState, uid: i64) -> AppResult<Vec<PlayRecord>> {
    // Episode plays keep only the episode: the show comes through it.
    let rows = sqlx::query(
        "SELECT p.id, COALESCE(p.title_id, e.title_id) AS title_id, p.episode_id, p.device, p.started_at, p.last_seen, p.position,
                t.title, t.poster, e.season, e.number, e.name AS episode_name FROM plays p
         LEFT JOIN episodes e ON e.id = p.episode_id LEFT JOIN titles t ON t.id = COALESCE(p.title_id, e.title_id)
         WHERE p.user_id = ? ORDER BY p.last_seen DESC LIMIT 300",
    )
    .bind(uid)
    .fetch_all(&state.db)
    .await?;
    Ok(
        rows.iter()
            .map(|r| PlayRecord {
                id: r.get("id"),
                episode_id: r.get("episode_id"),
                title_id: r.get("title_id"),
                title: r.get::<Option<String>, _>("title").unwrap_or_default(),
                poster: r.get("poster"),
                episode: r.get::<Option<i64>, _>("season").map(|s| format!("S{s:02}E{:02} · {}", r.get::<Option<i64>, _>("number").unwrap_or(0), r.get::<Option<String>, _>("episode_name").unwrap_or_default())),
                device: r.get("device"),
                started_at: r.get("started_at"),
                last_seen: r.get("last_seen"),
                position: r.get("position"),
            })
            .collect(),
    )
}

/// Notes a play for the activity page (one row per session; progress updates it).
pub async fn record_play(state: &AppState, user_id: i64, title_id: Option<i64>, episode_id: Option<i64>, device: &str, position: f64) {
    let now = now_text();
    // Same thing within the last 30 minutes: update that row.
    let recent: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM plays WHERE user_id = ? AND title_id IS ? AND episode_id IS ? AND last_seen > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-30 minutes') ORDER BY id DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(title_id)
    .bind(episode_id)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();
    let _ = match recent {
        Some(id) => sqlx::query("UPDATE plays SET last_seen = ?, position = MAX(position, ?) WHERE id = ?").bind(&now).bind(position).bind(id).execute(&state.db).await,
        None => sqlx::query("INSERT INTO plays (user_id, title_id, episode_id, device, started_at, last_seen, position) VALUES (?, ?, ?, ?, ?, ?, ?)")
            .bind(user_id)
            .bind(title_id)
            .bind(episode_id)
            .bind(device)
            .bind(&now)
            .bind(&now)
            .bind(position)
            .execute(&state.db)
            .await,
    };
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/family/{uid}/rules", get(get_rules).put(put_rules))
        .route("/api/family/{uid}/grants", get(list_grants))
        .route("/api/family/{uid}/activity", get(activity))
        .route("/api/me/history", get(my_history).delete(clear_history))
        .route("/api/me/history/{id}", delete(forget_play))
        .route("/api/family/grants", post(add_grant))
        .route("/api/family/grants/{id}", delete(remove_grant))
}

#[cfg(test)]
mod tests {
    use super::hours_allow;
    use chrono::NaiveDate;

    #[test]
    fn viewing_hours() {
        let v = serde_json::json!({ "weekday": ["07:00", "20:00"], "weekend": ["18:00", "01:00"] });
        let at = |d: u32, h: u32, m: u32| NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap();
        // Dec 1 2026 is a Tuesday; Dec 5 a Saturday.
        assert!(hours_allow(&v, at(1, 7, 0)));
        assert!(!hours_allow(&v, at(1, 20, 0)));
        assert!(!hours_allow(&v, at(1, 6, 59)));
        assert!(hours_allow(&v, at(5, 23, 30)));
        assert!(hours_allow(&v, at(5, 0, 30)));
        assert!(!hours_allow(&v, at(5, 12, 0)));
        assert!(hours_allow(&serde_json::json!({}), at(1, 3, 0)));
    }
}
