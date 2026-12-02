//! Requests: a kid asks to watch something (or anyone asks to get it), the
//! parent approves or denies from the inbox or straight from the phone
//! notification. Approving allows it for the kid (optionally for 24 hours)
//! and can download it ("Follow"). Until Matinee's own acquisition lands
//! (phase 7), downloads go through Sonarr and Radarr, and titles not in the
//! catalog are found with their lookup.

use crate::auth::User;
use crate::error::{bad, AppError, AppResult};
use crate::events::EventInput;
use crate::library::import::Arr;
use crate::notify::{self, Payload, PayloadAction};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use matinee_core::*;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/requests", get(list).post(create))
        .route("/api/requests/lookup", get(lookup))
        .route("/api/requests/{id}/approve", post(approve))
        .route("/api/requests/{id}/deny", post(deny))
        .route("/api/requests/{id}/cancel", post(cancel))
        .route("/api/requests/act/{id}/{token}/{action}", post(act))
        .route("/api/requests/{id}", axum::routing::delete(delete_request))
        .route("/api/requests/{id}/retry", post(retry))
        .route("/api/requests/quota", get(quota))
        .route("/api/requests/import-seerr", post(import_seerr))
        .route("/api/badges", get(badges))
}


/// The owner, and adults allowed to approve.
async fn approvers(state: &AppState, except: i64) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT u.id FROM users u LEFT JOIN user_rules r ON r.user_id = u.id
         WHERE u.disabled = 0 AND u.id != ? AND (u.role = 'owner' OR (u.role = 'adult' AND COALESCE(r.can_approve, 0) = 1))",
    )
    .bind(except)
    .fetch_all(&state.db)
    .await?)
}

async fn may_approve(state: &AppState, user: &User) -> AppResult<bool> {
    Ok(match user.role {
        Role::Owner => true,
        Role::Adult => sqlx::query_scalar::<_, bool>("SELECT can_approve FROM user_rules WHERE user_id = ?").bind(user.id).fetch_optional(&state.db).await?.unwrap_or(false),
        _ => false,
    })
}

fn row_dto(r: &sqlx::sqlite::SqliteRow) -> MediaRequest {
    MediaRequest {
        id: r.get("id"),
        user_id: r.get("user_id"),
        user_name: r.get("user_name"),
        user_avatar: r.get("user_avatar"),
        title_id: r.get("title_id"),
        kind: r.get("kind"),
        name: r.get("name"),
        year: r.get("year"),
        poster: r.get("poster"),
        overview: r.get("overview"),
        certification: r.get("certification"),
        seasons: serde_json::from_str(&r.get::<String, _>("seasons")).unwrap_or_default(),
        note: r.get("note"),
        status: r.get("status"),
        follow: r.get("follow"),
        reason: r.get("reason"),
        decided_by_name: r.get("decided_by_name"),
        decided_at: r.get("decided_at"),
        created_at: r.get("created_at"),
        for_kid: r.get::<String, _>("user_role") == "kid",
    }
}

const SELECT: &str = "SELECT q.*, u.display_name AS user_name, u.avatar AS user_avatar, u.role AS user_role, d.display_name AS decided_by_name
    FROM requests q JOIN users u ON u.id = q.user_id LEFT JOIN users d ON d.id = q.decided_by";

async fn one(state: &AppState, id: i64) -> AppResult<MediaRequest> {
    let r = sqlx::query(&format!("{SELECT} WHERE q.id = ?")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    Ok(row_dto(&r))
}

#[derive(Deserialize)]
struct ListQuery {
    /// mine (default), pending, all
    #[serde(default)]
    scope: String,
    /// pending, approved, available, denied, failed
    #[serde(default)]
    status: String,
    /// movie, series
    #[serde(default)]
    kind: String,
    /// someone's requests (approvers)
    user: Option<i64>,
}

async fn list(State(state): State<AppState>, user: User, q: Query<ListQuery>) -> AppResult<Json<Vec<MediaRequest>>> {
    let approver = may_approve(&state, &user).await?;
    let mut filter = match (q.scope.as_str(), approver) {
        ("pending", true) => "q.status = 'pending'".to_owned(),
        ("all", true) => match q.user { Some(u) => format!("q.user_id = {u}"), None => "1 = 1".to_owned() },
        _ => format!("q.user_id = {}", user.id),
    };
    if matches!(q.status.as_str(), "pending" | "approved" | "available" | "denied" | "failed") {
        filter.push_str(&format!(" AND q.status = '{}'", q.status));
    }
    if matches!(q.kind.as_str(), "movie" | "series") {
        filter.push_str(&format!(" AND q.kind = '{}'", q.kind));
    }
    let rows = sqlx::query(&format!("{SELECT} WHERE {filter} ORDER BY q.status = 'pending' DESC, q.created_at DESC LIMIT 300")).fetch_all(&state.db).await?;
    Ok(Json(rows.iter().map(row_dto).collect()))
}

/// The catalog title a lookup result is, if any.
async fn catalog_id(state: &AppState, r: &NewRequest) -> AppResult<Option<i64>> {
    if let Some(t) = r.title_id {
        return Ok(Some(t));
    }
    for (kind, v) in [("tmdb", r.tmdb_id.map(|x| x.to_string())), ("tvdb", r.tvdb_id.map(|x| x.to_string())), ("imdb", r.imdb_id.clone())] {
        if let Some(v) = v.filter(|v| !v.is_empty() && v != "0") {
            if let Some(t) = sqlx::query_scalar::<_, i64>("SELECT title_id FROM external_ids WHERE kind = ? AND value = ? LIMIT 1").bind(kind).bind(&v).fetch_optional(&state.db).await? {
                return Ok(Some(t));
            }
        }
    }
    Ok(None)
}

async fn create(State(state): State<AppState>, user: User, Json(mut r): Json<NewRequest>) -> AppResult<Json<MediaRequest>> {
    if user.role == Role::Guest {
        return Err(AppError::Forbidden);
    }
    r.title_id = catalog_id(&state, &r).await?;
    // Fill in from the catalog.
    if let Some(t) = r.title_id {
        let row = sqlx::query("SELECT kind, title, year, poster, overview, certification FROM titles WHERE id = ?").bind(t).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
        let kind: String = row.get("kind");
        r.kind = if kind == "movie" { "movie".into() } else { "series".into() };
        r.name = row.get("title");
        r.year = row.get("year");
        r.poster = r.poster.or(row.get("poster"));
        r.overview = row.get("overview");
        r.certification = row.get("certification");
    }
    if !matches!(r.kind.as_str(), "movie" | "series") || r.name.trim().is_empty() {
        return Err(bad("Say what you'd like."));
    }
    let note: String = r.note.trim().chars().take(300).collect();
    // Already asked?
    let dup: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM requests WHERE user_id = ? AND status = 'pending' AND ((title_id IS NOT NULL AND title_id = ?) OR (tmdb_id IS NOT NULL AND tmdb_id = ?) OR (tvdb_id IS NOT NULL AND tvdb_id = ?))",
    )
    .bind(user.id)
    .bind(r.title_id)
    .bind(r.tmdb_id)
    .bind(r.tvdb_id)
    .fetch_optional(&state.db)
    .await?;
    if let Some(id) = dup {
        return Ok(Json(one(&state, id).await?));
    }
    if crate::lists::is_blocked(&state, r.title_id, r.tmdb_id, r.imdb_id.as_deref()).await? {
        return Err(bad("That one can't be requested."));
    }
    // Weekly cap, then Seerr-style limits: movies, and seasons, per so many days.
    let quota: Option<i64> = sqlx::query_scalar("SELECT weekly_requests FROM user_rules WHERE user_id = ?").bind(user.id).fetch_optional(&state.db).await?.flatten();
    if let Some(q) = quota.filter(|_| user.role != Role::Owner) {
        let used: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE user_id = ? AND created_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-7 days')").bind(user.id).fetch_one(&state.db).await?;
        if used >= q {
            return Err(bad(format!("That's all {q} requests for this week. More can be asked for in a few days.")));
        }
    }
    let qu = quota_for(&state, &user).await?;
    if !qu.unlimited {
        if r.kind == "movie" && qu.movie_limit.is_some_and(|l| qu.movies_used >= l) {
            return Err(bad(format!("That's all {} movie requests for {} days.", qu.movie_limit.unwrap_or(0), qu.days)));
        }
        let asking = if r.seasons.is_empty() { 1 } else { r.seasons.len() as i64 };
        if r.kind == "series" && qu.season_limit.is_some_and(|l| qu.seasons_used + asking > l) {
            return Err(bad(format!("Not enough season requests left: {} of {} used in the last {} days.", qu.seasons_used, qu.season_limit.unwrap_or(0), qu.days)));
        }
    }
    let token = crate::auth::new_token()[..24].to_owned();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO requests (user_id, title_id, kind, tmdb_id, tvdb_id, imdb_id, name, year, poster, overview, certification, seasons, note, created_at, action_token)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(user.id)
    .bind(r.title_id)
    .bind(&r.kind)
    .bind(r.tmdb_id)
    .bind(r.tvdb_id)
    .bind(&r.imdb_id)
    .bind(r.name.trim())
    .bind(r.year)
    .bind(&r.poster)
    .bind(&r.overview)
    .bind(&r.certification)
    .bind(serde_json::to_string(&r.seasons).map_err(anyhow::Error::from)?)
    .bind(&note)
    .bind(crate::family::now_text())
    .bind(&token)
    .fetch_one(&state.db)
    .await?;
    let who: String = sqlx::query_scalar("SELECT display_name FROM users WHERE id = ?").bind(user.id).fetch_one(&state.db).await?;
    state.events.emit(EventInput::new("request.created", Level::Info, "requests", format!("{who} requested {}", r.name)).by(user.id)).await;
    // The owner's own requests, and adults set to auto-approve, go straight through.
    let auto = user.role == Role::Owner
        || (user.role == Role::Adult && sqlx::query_scalar::<_, bool>("SELECT auto_approve FROM user_rules WHERE user_id = ?").bind(user.id).fetch_optional(&state.db).await?.unwrap_or(false));
    if auto {
        decide(&state, id, user.id, true, &Decision { follow: true, ..Default::default() }).await?;
    } else {
        notify_approvers(&state, id, &token).await;
    }
    Ok(Json(one(&state, id).await?))
}

fn rating_line(cert: &str) -> String {
    if cert.is_empty() { "Not rated".into() } else { format!("Rated {cert}") }
}

async fn notify_approvers(state: &AppState, id: i64, token: &str) {
    let Ok(q) = one(state, id).await else { return };
    let Ok(to) = approvers(state, q.user_id).await else { return };
    let base = state.settings.text("general.public_url").trim_end_matches('/').to_owned();
    let act = |a: &str| format!("{base}/api/requests/act/{id}/{token}/{a}");
    let title = format!("{} wants to watch {}", q.user_name, q.name);
    let mut body = format!("{}{} · {}", q.name, q.year.map(|y| format!(" ({y})")).unwrap_or_default(), rating_line(&q.certification));
    if !q.note.is_empty() {
        body.push_str(&format!("\n“{}”", q.note));
    }
    let page = format!("{base}/#requests");
    let poster = q.poster.as_ref().map(|p| format!("{base}/api/img?src={}&w=300", url::form_urlencoded::byte_serialize(p.as_bytes()).collect::<String>()));
    let payload = Payload {
        title: title.clone(),
        body: body.clone(),
        url: page.clone(),
        tag: Some(format!("request-{id}")),
        image: poster,
        actions: if q.for_kid {
            vec![PayloadAction { title: "Approve".into(), url: act("approve") }, PayloadAction { title: "Deny".into(), url: act("deny") }]
        } else {
            vec![PayloadAction { title: "Approve".into(), url: act("follow") }, PayloadAction { title: "Deny".into(), url: act("deny") }]
        },
    };
    notify::send(state, &to, "request_pending", &payload).await;
    let reply = |a: &str| format!("req:{id}:{token}:{a}");
    let actions = if q.for_kid {
        vec![("Approve".into(), reply("approve")), ("For 24 h".into(), reply("day")), ("Deny".into(), reply("deny"))]
    } else {
        vec![("Approve".into(), reply("follow")), ("Deny".into(), reply("deny"))]
    };
    notify::ntfy(state, &title, &body, Some(&page), &actions, "high").await;
}

/// Approve or deny. Approving a kid's request allows it for them (optionally
/// for a while); Follow (or a title not on the drive) also downloads it.
pub async fn decide(state: &AppState, id: i64, by: i64, approve: bool, d: &Decision) -> AppResult<MediaRequest> {
    let q = one(state, id).await?;
    if q.status != "pending" {
        return Err(bad(format!("Already {}.", q.status)));
    }
    let now = crate::family::now_text();
    if !approve {
        sqlx::query("UPDATE requests SET status = 'denied', reason = ?, decided_by = ?, decided_at = ? WHERE id = ?").bind(d.reason.trim()).bind(by).bind(&now).bind(id).execute(&state.db).await?;
    } else {
        if q.for_kid {
            if let Some(t) = q.title_id {
                let seasons = if q.seasons.is_empty() { vec![None] } else { q.seasons.iter().map(|s| Some(*s)).collect() };
                for s in seasons {
                    crate::family::grant(state, by, Some(q.user_id), t, s, d.hours, Some(id)).await?;
                }
            }
        }
        let on_drive: bool = match q.title_id {
            Some(t) => sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM media_files WHERE title_id = ? AND present = 1)").bind(t).fetch_one(&state.db).await?,
            None => false,
        };
        let follow = d.follow || !on_drive;
        let mut status = "approved";
        let mut reason = String::new();
        if follow {
            if let Err(e) = acquire(state, &q).await {
                tracing::warn!("request {id}: couldn't start the download: {e:#}");
                reason = format!("Couldn't start the download: {e:#}");
                if !q.for_kid || q.title_id.is_none() {
                    status = "failed";
                }
                if let Ok(to) = approvers(state, -1).await {
                    let base = state.settings.text("general.public_url").trim_end_matches('/').to_owned();
                    notify::send(state, &to, "request_failed", &Payload { title: format!("{}: download didn't start", q.name), body: reason.clone(), url: format!("{base}/#requests"), ..Default::default() }).await;
                }
            }
        } else if on_drive {
            status = "available";
        }
        sqlx::query("UPDATE requests SET status = ?, follow = ?, reason = ?, decided_by = ?, decided_at = ? WHERE id = ?")
            .bind(status)
            .bind(follow)
            .bind(&reason)
            .bind(by)
            .bind(&now)
            .bind(id)
            .execute(&state.db)
            .await?;
    }
    let after = one(state, id).await?;
    let who: String = sqlx::query_scalar("SELECT display_name FROM users WHERE id = ?").bind(by).fetch_one(&state.db).await?;
    state
        .events
        .emit(EventInput::new("request.decided", Level::Info, "requests", format!("{who} {} {}'s request for {}", if approve { "approved" } else { "denied" }, after.user_name, after.name)).by(by))
        .await;
    // Tell the person who asked (unless they answered it themselves).
    if after.user_id != by {
        let body = match (approve, after.status.as_str()) {
            (false, _) => if after.reason.is_empty() { "Not this time.".to_owned() } else { after.reason.clone() },
            (true, "available") => "It's ready to watch.".into(),
            (true, _) => "It's on its way; you'll get another message when it's ready.".into(),
        };
        let base = state.settings.text("general.public_url").trim_end_matches('/').to_owned();
        notify::send(
            state,
            &[after.user_id],
            if approve { "request_approved" } else { "request_denied" },
            &Payload { title: format!("{}: {}", after.name, if approve { "yes!" } else { "no" }), body, url: format!("{base}/#requests"), tag: Some(format!("request-{id}")), ..Default::default() },
        )
        .await;
    }
    Ok(after)
}

async fn approve(State(state): State<AppState>, user: User, Path(id): Path<i64>, Json(d): Json<Decision>) -> AppResult<Json<MediaRequest>> {
    if !may_approve(&state, &user).await? {
        return Err(AppError::Forbidden);
    }
    Ok(Json(decide(&state, id, user.id, true, &d).await?))
}

async fn deny(State(state): State<AppState>, user: User, Path(id): Path<i64>, Json(d): Json<Decision>) -> AppResult<Json<MediaRequest>> {
    if !may_approve(&state, &user).await? {
        return Err(AppError::Forbidden);
    }
    Ok(Json(decide(&state, id, user.id, false, &d).await?))
}

async fn cancel(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<()>> {
    let n = sqlx::query("DELETE FROM requests WHERE id = ? AND user_id = ? AND status = 'pending'").bind(id).bind(user.id).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(bad("Only a waiting request can be taken back."));
    }
    Ok(Json(()))
}

/// The notification buttons: the request's secret stands in for signing in.
/// The decision is recorded as the owner's.
pub async fn act_with_token(state: &AppState, id: i64, token: &str, action: &str) -> AppResult<String> {
    let ok: bool = sqlx::query_scalar("SELECT COUNT(*) > 0 FROM requests WHERE id = ? AND action_token = ?").bind(id).bind(token).fetch_one(&state.db).await?;
    if !ok {
        return Err(AppError::NotFound);
    }
    let owner: i64 = sqlx::query_scalar("SELECT id FROM users WHERE role = 'owner' ORDER BY id LIMIT 1").fetch_one(&state.db).await?;
    let (approve, d) = match action {
        "approve" => (true, Decision::default()),
        "follow" => (true, Decision { follow: true, ..Default::default() }),
        "day" => (true, Decision { hours: Some(24), ..Default::default() }),
        "deny" => (false, Decision::default()),
        _ => return Err(AppError::NotFound),
    };
    let q = decide(state, id, owner, approve, &d).await?;
    Ok(format!("{} {}'s request for {}", if approve { "Approved" } else { "Denied" }, q.user_name, q.name))
}

async fn act(State(state): State<AppState>, Path((id, token, action)): Path<(i64, String, String)>) -> AppResult<Json<String>> {
    Ok(Json(act_with_token(&state, id, &token, &action).await?))
}

// ---------- Getting it (Sonarr / Radarr until phase 7) ----------

async fn acquire(state: &AppState, q: &MediaRequest) -> anyhow::Result<()> {
    // After the cutover, Matinee adds and finds movies itself.
    if q.kind == "movie" && crate::acquire::sync::mode(state, "movie") == "matinee" {
        let from_request: Option<i64> = sqlx::query_scalar("SELECT tmdb_id FROM requests WHERE id = ?").bind(q.id).fetch_one(&state.db).await?;
        let from_title: Option<i64> = match q.title_id {
            Some(t) => sqlx::query_scalar("SELECT CAST(value AS INTEGER) FROM external_ids WHERE title_id = ? AND kind = 'tmdb'").bind(t).fetch_optional(&state.db).await?,
            None => None,
        };
        let tmdb = from_title.or(from_request).ok_or_else(|| anyhow::anyhow!("no TMDB id for {}", q.name))?;
        let id = crate::acquire::movies::add_movie(state, &crate::acquire::movies::AddMovie { tmdb, monitored: Some(true), search: true, ..Default::default() }).await?;
        sqlx::query("UPDATE requests SET title_id = COALESCE(title_id, ?) WHERE id = ?").bind(id).bind(q.id).execute(&state.db).await?;
        return Ok(());
    }
    // After the Sonarr cutover, shows too (the asked-for seasons, else all).
    if q.kind == "series" && crate::acquire::sync::mode(state, "series") == "matinee" {
        let from_request: Option<i64> = sqlx::query_scalar("SELECT tvdb_id FROM requests WHERE id = ?").bind(q.id).fetch_one(&state.db).await?;
        let from_title: Option<i64> = match q.title_id {
            Some(t) => sqlx::query_scalar("SELECT CAST(value AS INTEGER) FROM external_ids WHERE title_id = ? AND kind = 'tvdb'").bind(t).fetch_optional(&state.db).await?,
            None => None,
        };
        let tvdb = from_title.or(from_request).ok_or_else(|| anyhow::anyhow!("no TVDB id for {}", q.name))?;
        let id = crate::acquire::series::add_series(state, &crate::acquire::series::AddSeries { tvdb, monitored: Some(true), seasons: q.seasons.clone(), search: true, ..Default::default() }).await?;
        sqlx::query("UPDATE requests SET title_id = COALESCE(title_id, ?) WHERE id = ?").bind(id).bind(q.id).execute(&state.db).await?;
        return Ok(());
    }
    let app = if q.kind == "movie" { "radarr" } else { "sonarr" };
    let arr = Arr::new(state, app)?.ok_or_else(|| anyhow::anyhow!("{app} isn't set up"))?;
    // Already in the app: monitor it (and the asked-for seasons) and search.
    let source: Option<(String, i64)> = match q.title_id {
        Some(t) => sqlx::query_as("SELECT source, source_id FROM titles WHERE id = ?").bind(t).fetch_optional(&state.db).await?,
        None => None,
    };
    if let Some((src, sid)) = source.filter(|(s, _)| s == app) {
        let path = if app == "radarr" { format!("movie/{sid}") } else { format!("series/{sid}") };
        let mut item = arr.get(&path).await?;
        item["monitored"] = json!(true);
        if app == "sonarr" {
            if let Some(seasons) = item.get_mut("seasons").and_then(Value::as_array_mut) {
                for s in seasons.iter_mut() {
                    let n = s.get("seasonNumber").and_then(Value::as_i64).unwrap_or(0);
                    if n > 0 && (q.seasons.is_empty() || q.seasons.contains(&n)) {
                        s["monitored"] = json!(true);
                    }
                }
            }
        }
        arr.put(&path, &item).await?;
        let cmd = if app == "radarr" { json!({ "name": "MoviesSearch", "movieIds": [sid] }) } else { json!({ "name": "SeriesSearch", "seriesId": sid }) };
        arr.post("command", &cmd).await?;
        let _ = src;
        return Ok(());
    }
    // New to the app: look it up there and add it, searching right away.
    let term = match (q.kind.as_str(), sqlx::query_scalar::<_, Option<i64>>("SELECT tmdb_id FROM requests WHERE id = ?").bind(q.id).fetch_one(&state.db).await?, sqlx::query_scalar::<_, Option<i64>>("SELECT tvdb_id FROM requests WHERE id = ?").bind(q.id).fetch_one(&state.db).await?) {
        ("movie", Some(tmdb), _) => format!("tmdb:{tmdb}"),
        ("series", _, Some(tvdb)) => format!("tvdb:{tvdb}"),
        _ => q.name.clone(),
    };
    let found = arr.get(&format!("{}/lookup?term={}", if app == "radarr" { "movie" } else { "series" }, url::form_urlencoded::byte_serialize(term.as_bytes()).collect::<String>())).await?;
    let mut item = found.as_array().and_then(|a| a.first()).cloned().ok_or_else(|| anyhow::anyhow!("{app} couldn't find {}", q.name))?;
    let profiles = arr.get("qualityprofile").await?;
    let roots = arr.get("rootfolder").await?;
    // The chosen profile / folder (by name or path), else the app's first.
    let want_profile = state.settings.text(&format!("requests.{app}_profile"));
    let want_root = state.settings.text(&format!("requests.{app}_root"));
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let profile = list(&profiles)
        .iter()
        .find(|p| !want_profile.is_empty() && p.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(&want_profile)))
        .or(list(&profiles).first())
        .and_then(|p| p.get("id"))
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("{app} has no quality profile"))?;
    let root = list(&roots)
        .iter()
        .find(|r| !want_root.is_empty() && r.get("path").and_then(Value::as_str) == Some(want_root.as_str()))
        .or(list(&roots).first())
        .and_then(|r| r.get("path"))
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("{app} has no root folder"))?;
    // Who asked, as an *arr tag ("matinee-chloe"), when that's turned on.
    if state.settings.bool("requests.tag_requests") {
        let who: String = sqlx::query_scalar("SELECT username FROM users WHERE id = ?").bind(q.user_id).fetch_one(&state.db).await?;
        let label = format!("matinee-{}", who.to_lowercase());
        let tags = arr.get("tag").await?;
        let id = match list(&tags).iter().find(|t| t.get("label").and_then(Value::as_str) == Some(label.as_str())).and_then(|t| t.get("id").cloned()) {
            Some(id) => id,
            None => arr.post("tag", &json!({ "label": label })).await?.get("id").cloned().unwrap_or(Value::Null),
        };
        if !id.is_null() {
            item["tags"] = json!([id]);
        }
    }
    item["qualityProfileId"] = profile;
    item["rootFolderPath"] = root;
    item["monitored"] = json!(true);
    if app == "radarr" {
        item["addOptions"] = json!({ "searchForMovie": true });
        let min = state.settings.text("requests.radarr_min_availability");
        item["minimumAvailability"] = json!(if min.is_empty() { "released".to_owned() } else { min });
    } else {
        item["seasonFolder"] = json!(true);
        if let Some(seasons) = item.get_mut("seasons").and_then(Value::as_array_mut) {
            for s in seasons.iter_mut() {
                let n = s.get("seasonNumber").and_then(Value::as_i64).unwrap_or(0);
                s["monitored"] = json!(n > 0 && (q.seasons.is_empty() || q.seasons.contains(&n)));
            }
        }
        item["addOptions"] = json!({ "searchForMissingEpisodes": true, "monitor": if q.seasons.is_empty() { "all" } else { "none" } });
        item["monitorNewItems"] = json!(if state.settings.bool("requests.sonarr_monitor_new") { "all" } else { "none" });
    }
    arr.post(if app == "radarr" { "movie" } else { "series" }, &item).await?;
    // Pull it into the catalog soon so the request can link up.
    state.scheduler.run_now("library_import");
    Ok(())
}

/// Links approved requests to catalog titles as they appear (allowing them for
/// the kid who asked), and marks them available when files arrive.
pub async fn follow_up(state: &AppState) -> anyhow::Result<String> {
    // Failed downloads get tried again, three times in all (the *arr may have been down).
    let failed = sqlx::query(&format!("{SELECT} WHERE q.status = 'failed' AND q.attempts < 3")).fetch_all(&state.db).await?;
    for r in failed {
        let q = row_dto(&r);
        sqlx::query("UPDATE requests SET attempts = attempts + 1 WHERE id = ?").bind(q.id).execute(&state.db).await?;
        if acquire(state, &q).await.is_ok() {
            sqlx::query("UPDATE requests SET status = 'approved', reason = '' WHERE id = ?").bind(q.id).execute(&state.db).await?;
        }
    }
    let rows = sqlx::query(&format!("{SELECT} WHERE q.status = 'approved'")).fetch_all(&state.db).await?;
    let mut ready = 0;
    for r in rows {
        let q = row_dto(&r);
        let mut title = q.title_id;
        if title.is_none() {
            let nr = NewRequest {
                tmdb_id: r.get("tmdb_id"),
                tvdb_id: r.get("tvdb_id"),
                imdb_id: r.get("imdb_id"),
                ..Default::default()
            };
            title = catalog_id(state, &nr).await.ok().flatten();
            if let Some(t) = title {
                sqlx::query("UPDATE requests SET title_id = ? WHERE id = ?").bind(t).bind(q.id).execute(&state.db).await?;
                if q.for_kid {
                    let by: i64 = r.get::<Option<i64>, _>("decided_by").unwrap_or(q.user_id);
                    crate::family::grant(state, by, Some(q.user_id), t, None, None, Some(q.id)).await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
                }
            }
        }
        let Some(t) = title else { continue };
        let has: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM media_files WHERE title_id = ? AND present = 1)").bind(t).fetch_one(&state.db).await?;
        if has {
            sqlx::query("UPDATE requests SET status = 'available' WHERE id = ?").bind(q.id).execute(&state.db).await?;
            ready += 1;
            let base = state.settings.text("general.public_url").trim_end_matches('/').to_owned();
            notify::send(state, &[q.user_id], "request_available", &Payload { title: format!("{} is ready", q.name), body: "It's ready to watch.".into(), url: format!("{base}/#title/{t}"), tag: Some(format!("request-{}", q.id)), ..Default::default() }).await;
        }
    }
    Ok(format!("{ready} requests became available"))
}

// ---------- Finding something to request ----------

#[derive(Deserialize)]
struct LookupQuery {
    q: String,
}

async fn lookup(State(state): State<AppState>, user: User, q: Query<LookupQuery>) -> AppResult<Json<Vec<LookupResult>>> {
    if user.role == Role::Guest {
        return Err(AppError::Forbidden);
    }
    let term = q.q.trim().to_owned();
    if term.len() < 2 {
        return Ok(Json(Vec::new()));
    }
    let mut out: Vec<LookupResult> = Vec::new();
    for (app, kind) in [("radarr", "movie"), ("sonarr", "series")] {
        // Once Matinee has taken over from the app, the same metadata
        // services the app used answer directly.
        let Ok(Some(arr)) = Arr::new(&state, app) else {
            let Ok(found) = crate::acquire::metadata::search_titles(&state, kind, &term).await else { continue };
            for m in found.into_iter().take(12) {
                out.push(LookupResult {
                    kind: kind.into(),
                    name: m.title,
                    year: m.year,
                    overview: m.overview,
                    poster: m.poster,
                    certification: m.certification,
                    tmdb_id: m.tmdb_id,
                    tvdb_id: m.tvdb_id,
                    imdb_id: m.imdb_id,
                    seasons: m.seasons.into_iter().filter(|n| *n > 0).collect(),
                    ..Default::default()
                });
            }
            continue;
        };
        let path = format!("{}/lookup?term={}", if kind == "movie" { "movie" } else { "series" }, url::form_urlencoded::byte_serialize(term.as_bytes()).collect::<String>());
        let Ok(found) = arr.get(&path).await else { continue };
        for v in found.as_array().into_iter().flatten().take(12) {
            let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            let poster = v.get("images").and_then(Value::as_array).and_then(|a| a.iter().find(|i| i.get("coverType").and_then(Value::as_str) == Some("poster"))).and_then(|i| i.get("remoteUrl").and_then(Value::as_str)).map(str::to_owned);
            out.push(LookupResult {
                kind: kind.into(),
                name: s("title"),
                year: v.get("year").and_then(Value::as_i64).filter(|y| *y > 0),
                overview: s("overview"),
                poster,
                certification: s("certification"),
                tmdb_id: v.get("tmdbId").and_then(Value::as_i64).filter(|x| *x > 0),
                tvdb_id: v.get("tvdbId").and_then(Value::as_i64).filter(|x| *x > 0),
                imdb_id: v.get("imdbId").and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_owned),
                seasons: v.get("seasons").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.get("seasonNumber").and_then(Value::as_i64)).filter(|n| *n > 0).collect()).unwrap_or_default(),
                ..Default::default()
            });
        }
    }
    // Which are in the catalog, allowed already, or already asked for.
    let viewer = crate::family::viewer(&state, &user).await?;
    for r in out.iter_mut() {
        let nr = NewRequest { tmdb_id: r.tmdb_id, tvdb_id: r.tvdb_id, imdb_id: r.imdb_id.clone(), ..Default::default() };
        r.title_id = catalog_id(&state, &nr).await?;
        r.allowed = match (&viewer.filter, r.title_id) {
            (None, Some(_)) => true,
            (Some(f), Some(t)) => sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM titles t WHERE t.id = ? AND {f})")).bind(t).fetch_one(&state.db).await?,
            _ => false,
        };
        r.pending = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM requests WHERE user_id = ? AND status IN ('pending', 'approved') AND ((tmdb_id IS NOT NULL AND tmdb_id = ?) OR (tvdb_id IS NOT NULL AND tvdb_id = ?) OR (title_id IS NOT NULL AND title_id = ?)))",
        )
        .bind(user.id)
        .bind(r.tmdb_id)
        .bind(r.tvdb_id)
        .bind(r.title_id)
        .fetch_one(&state.db)
        .await?;
    }
    Ok(Json(out))
}

#[cfg(test)]
mod tests {
    #[test]
    fn rating_text() {
        assert_eq!(super::rating_line(""), "Not rated");
        assert_eq!(super::rating_line("PG"), "Rated PG");
    }
}

// ---------- Quotas, badges, housekeeping ----------

/// Someone's limits and what they've used (Seerr-style: per so many days).
pub async fn quota_for(state: &AppState, user: &User) -> AppResult<Quota> {
    let r = sqlx::query("SELECT movie_limit, season_limit, quota_days FROM user_rules WHERE user_id = ?").bind(user.id).fetch_optional(&state.db).await?;
    let own = |k: &str| r.as_ref().and_then(|r| r.get::<Option<i64>, _>(k));
    let global = |k: &str| Some(state.settings.number(k)).filter(|n| *n > 0);
    let movie_limit = own("movie_limit").or(global("requests.movie_limit"));
    let season_limit = own("season_limit").or(global("requests.season_limit"));
    let days = own("quota_days").or(global("requests.quota_days")).unwrap_or(7).max(1);
    let since = format!("-{days} days");
    let movies_used: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE user_id = ? AND kind = 'movie' AND status != 'denied' AND created_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?)")
        .bind(user.id)
        .bind(&since)
        .fetch_one(&state.db)
        .await?;
    let seasons_used: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(MAX(1, json_array_length(seasons))), 0) FROM requests WHERE user_id = ? AND kind = 'series' AND status != 'denied' AND created_at > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?)",
    )
    .bind(user.id)
    .bind(&since)
    .fetch_one(&state.db)
    .await?;
    let unlimited = user.role == Role::Owner || (movie_limit.is_none() && season_limit.is_none());
    Ok(Quota { days, movies_used, movie_limit, seasons_used, season_limit, unlimited })
}

async fn quota(State(state): State<AppState>, user: User) -> AppResult<Json<Quota>> {
    Ok(Json(quota_for(&state, &user).await?))
}

/// Waiting requests and open problem reports (for the sidebar).
async fn badges(State(state): State<AppState>, user: User) -> AppResult<Json<Badges>> {
    let manager = may_approve(&state, &user).await?;
    let pending: i64 = if manager {
        sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE status = 'pending'").fetch_one(&state.db).await?
    } else {
        0
    };
    let issues: i64 = if manager {
        sqlx::query_scalar("SELECT COUNT(*) FROM issues WHERE status = 'open'").fetch_one(&state.db).await?
    } else {
        0
    };
    Ok(Json(Badges { pending_requests: pending, open_issues: issues }))
}

async fn delete_request(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<()>> {
    if user.role != Role::Owner {
        return Err(AppError::Forbidden);
    }
    sqlx::query("DELETE FROM requests WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(Json(()))
}

/// Send an approved or failed request to the download again.
async fn retry(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<MediaRequest>> {
    if !may_approve(&state, &user).await? {
        return Err(AppError::Forbidden);
    }
    let q = one(&state, id).await?;
    if !matches!(q.status.as_str(), "failed" | "approved") {
        return Err(bad("Only approved or failed requests can be tried again."));
    }
    match acquire(&state, &q).await {
        Ok(()) => {
            sqlx::query("UPDATE requests SET status = 'approved', reason = '', attempts = 0 WHERE id = ?").bind(id).execute(&state.db).await?;
        }
        Err(e) => {
            sqlx::query("UPDATE requests SET status = 'failed', reason = ? WHERE id = ?").bind(format!("Couldn't start the download: {e:#}")).bind(id).execute(&state.db).await?;
        }
    }
    Ok(Json(one(&state, id).await?))
}

// ---------- Seerr import (once) ----------

/// Brings Seerr's requests and watchlist across, as the owner's.
async fn import_seerr(State(state): State<AppState>, user: User) -> AppResult<Json<String>> {
    if user.role != Role::Owner {
        return Err(AppError::Forbidden);
    }
    let path = std::path::PathBuf::from(state.settings.text("requests.seerr_dir")).join("db/db.sqlite3");
    let opts = sqlx::sqlite::SqliteConnectOptions::new().filename(&path).read_only(true).immutable(true);
    let mut conn = sqlx::ConnectOptions::connect(&opts).await.map_err(|e| bad(format!("Can't open Seerr's database ({}): {e}", path.display())))?;
    let rows = sqlx::query(
        "SELECT r.id, r.status, r.type, r.createdAt, m.tmdbId, m.tvdbId, m.imdbId, m.status AS media_status,
                (SELECT group_concat(s.seasonNumber) FROM season_request s WHERE s.requestId = r.id) AS seasons
         FROM media_request r JOIN media m ON m.id = r.mediaId",
    )
    .fetch_all(&mut conn)
    .await
    .map_err(|e| bad(format!("Seerr's database looks different: {e}")))?;
    let watch = sqlx::query("SELECT w.title, w.mediaType, w.tmdbId, w.createdAt FROM watchlist w").fetch_all(&mut conn).await.unwrap_or_default();
    let (mut added, mut skipped) = (0, 0);
    for r in rows {
        let kind = if r.get::<String, _>("type") == "movie" { "movie" } else { "series" };
        let tmdb: Option<i64> = r.get("tmdbId");
        let tvdb: Option<i64> = r.get("tvdbId");
        let imdb: Option<String> = r.get("imdbId");
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM requests WHERE kind = ? AND tmdb_id IS ? AND source = 'seerr')").bind(kind).bind(tmdb).fetch_one(&state.db).await?;
        if exists {
            skipped += 1;
            continue;
        }
        let nr = NewRequest { tmdb_id: tmdb, tvdb_id: tvdb, imdb_id: imdb.clone(), ..Default::default() };
        let title_id = catalog_id(&state, &nr).await?;
        let (name, year, poster): (String, Option<i64>, Option<String>) = match title_id {
            Some(t) => sqlx::query_as("SELECT title, year, poster FROM titles WHERE id = ?").bind(t).fetch_one(&state.db).await?,
            None => (format!("TMDB {}", tmdb.unwrap_or(0)), None, None),
        };
        // Seerr: request 1 pending, 2 approved, 3 declined; media 5 available, 4 partly.
        let media: i64 = r.get("media_status");
        let status = match (r.get::<i64, _>("status"), media) {
            (3, _) => "denied",
            (_, 5) | (_, 4) => "available",
            (1, _) => "pending",
            _ => "approved",
        };
        let seasons: Vec<i64> = r.get::<Option<String>, _>("seasons").unwrap_or_default().split(',').filter_map(|x| x.parse().ok()).collect();
        sqlx::query(
            "INSERT INTO requests (user_id, title_id, kind, tmdb_id, tvdb_id, imdb_id, name, year, poster, seasons, status, follow, created_at, action_token, source)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, 'seerr')",
        )
        .bind(user.id)
        .bind(title_id)
        .bind(kind)
        .bind(tmdb)
        .bind(tvdb)
        .bind(&imdb)
        .bind(&name)
        .bind(year)
        .bind(&poster)
        .bind(serde_json::to_string(&seasons).map_err(anyhow::Error::from)?)
        .bind(status)
        .bind(r.get::<Option<String>, _>("createdAt").unwrap_or_else(crate::family::now_text))
        .bind(&crate::auth::new_token()[..24])
        .execute(&state.db)
        .await?;
        added += 1;
    }
    let mut watched = 0;
    for w in watch {
        let kind = if w.get::<String, _>("mediaType") == "movie" { "movie" } else { "series" };
        let tmdb: Option<i64> = w.get("tmdbId");
        let nr = NewRequest { tmdb_id: tmdb, ..Default::default() };
        let title_id = catalog_id(&state, &nr).await?;
        let n = sqlx::query("INSERT OR IGNORE INTO watchlist (user_id, title_id, kind, tmdb_id, name, added_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(user.id)
            .bind(title_id)
            .bind(kind)
            .bind(tmdb)
            .bind(w.get::<Option<String>, _>("title").unwrap_or_default())
            .bind(w.get::<Option<String>, _>("createdAt").unwrap_or_else(crate::family::now_text))
            .execute(&state.db)
            .await?
            .rows_affected();
        watched += n;
    }
    Ok(Json(format!("Imported {added} requests ({skipped} already here) and {watched} watchlist titles from Seerr")))
}
