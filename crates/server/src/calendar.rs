//! One calendar for everything (phase 9): episode air times, movie release
//! dates (cinema, digital, physical) and sports events with "Live now",
//! filtered per person like every other list (kids see approved titles only).
//! Also a private iCal feed for phones and calendar apps, and a JSON one for
//! the Hearth widget.

use crate::AppState;
use crate::auth::{User, hash_token, new_token};
use crate::error::{AppError, AppResult, bad};
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use matinee_core::*;
use serde::Deserialize;
use sqlx::Row;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Range {
    /// YYYY-MM-DD (default: a week ago).
    pub start: Option<String>,
    /// YYYY-MM-DD, exclusive (default: four weeks ahead).
    pub end: Option<String>,
    /// Include unmonitored ones.
    pub unmonitored: bool,
}

fn date(s: Option<&str>, default: NaiveDate) -> NaiveDate {
    s.and_then(|s| NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d").ok()).unwrap_or(default)
}

/// Every event between two dates that this person may see.
pub async fn events(state: &AppState, viewer: &crate::family::Viewer, from: NaiveDate, to: NaiveDate, unmonitored: bool) -> anyhow::Result<Vec<CalendarEvent>> {
    let filter = viewer.filter.clone().map(|f| format!("AND {f}")).unwrap_or_default();
    let (a, b) = (from.format("%Y-%m-%d").to_string(), to.format("%Y-%m-%d").to_string());
    let now = Utc::now();
    let mut out = Vec::new();
    // Episodes and sports events (air_date_utc, else the air date).
    let rows = sqlx::query(&format!(
        "SELECT e.id, e.title_id, e.season, e.number, e.name, e.air_date, e.air_date_utc, e.monitored, COALESCE(NULLIF(e.runtime, 0), t.runtime, 0) AS runtime,
                e.monitored_parts, t.kind, t.title, t.poster,
                EXISTS (SELECT 1 FROM media_files f WHERE f.present = 1 AND (f.episode_id = e.id OR f.path = e.file_path)) AS have
         FROM episodes e JOIN titles t ON t.id = e.title_id
         WHERE COALESCE(substr(e.air_date_utc, 1, 10), e.air_date) >= ? AND COALESCE(substr(e.air_date_utc, 1, 10), e.air_date) < ? {} {filter}
         ORDER BY COALESCE(e.air_date_utc, e.air_date)",
        if unmonitored { "" } else { "AND e.monitored = 1" }
    ))
    .bind(&a)
    .bind(&b)
    .fetch_all(&state.db)
    .await?;
    for r in rows {
        let kind: String = r.get("kind");
        let utc: Option<String> = r.get("air_date_utc");
        let runtime: i64 = r.get("runtime");
        let monitored: bool = r.get("monitored");
        let have: bool = r.get("have");
        let start = utc.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&Utc));
        let end = start.map(|s| s + TimeDelta::minutes(runtime.max(if kind == "sports" { 180 } else { 30 })));
        let airing = matches!((start, end), (Some(s), Some(e)) if s <= now && now < e);
        let status = if have {
            "downloaded"
        } else if airing {
            "airing"
        } else if start.is_some_and(|s| s > now) || (start.is_none() && r.get::<Option<String>, _>("air_date").is_some_and(|d| d > now.format("%Y-%m-%d").to_string())) {
            "upcoming"
        } else if !monitored {
            "unmonitored"
        } else {
            "missing"
        };
        let name: String = r.get("name");
        let subtitle = if kind == "sports" {
            let parts: Option<String> = r.get("monitored_parts");
            match parts.filter(|p| !p.is_empty()) {
                Some(p) => format!("{name} · {p}"),
                None => name,
            }
        } else {
            format!("S{:02}E{:02}{}", r.get::<i64, _>("season"), r.get::<i64, _>("number"), if name.is_empty() { String::new() } else { format!(" · {name}") })
        };
        out.push(CalendarEvent {
            kind: if kind == "sports" { "sports".into() } else { "episode".into() },
            title_id: r.get("title_id"),
            episode_id: Some(r.get("id")),
            title: r.get("title"),
            subtitle,
            start: start.map(|s| s.to_rfc3339()).unwrap_or_else(|| r.get::<Option<String>, _>("air_date").unwrap_or_default()),
            all_day: start.is_none(),
            runtime,
            status: status.into(),
            monitored,
            poster: r.get("poster"),
            live: kind == "sports" && airing,
        });
    }
    // Movies: each release date is its own entry (Radarr's calendar).
    let rows = sqlx::query(&format!(
        "SELECT t.id, t.title, t.year, t.poster, t.monitored, t.runtime, t.in_cinemas, t.release_digital, t.release_physical,
                EXISTS (SELECT 1 FROM media_files f WHERE f.present = 1 AND f.title_id = t.id) AS have
         FROM titles t WHERE t.kind = 'movie' {} {filter}
           AND ((substr(t.in_cinemas, 1, 10) >= ?1 AND substr(t.in_cinemas, 1, 10) < ?2) OR (substr(t.release_digital, 1, 10) >= ?1 AND substr(t.release_digital, 1, 10) < ?2)
             OR (substr(t.release_physical, 1, 10) >= ?1 AND substr(t.release_physical, 1, 10) < ?2))",
        if unmonitored { "" } else { "AND t.monitored = 1" }
    ))
    .bind(&a)
    .bind(&b)
    .fetch_all(&state.db)
    .await?;
    let today = now.format("%Y-%m-%d").to_string();
    for r in rows {
        let have: bool = r.get("have");
        let monitored: bool = r.get("monitored");
        for (col, kind, label) in [("in_cinemas", "cinema", "In cinemas"), ("release_digital", "digital", "Digital release"), ("release_physical", "physical", "On disc")] {
            let Some(d) = r.get::<Option<String>, _>(col).and_then(|d| d.get(..10).map(str::to_owned)) else { continue };
            if d < a || d >= b {
                continue;
            }
            out.push(CalendarEvent {
                kind: kind.into(),
                title_id: r.get("id"),
                episode_id: None,
                title: r.get("title"),
                subtitle: label.into(),
                start: d.clone(),
                all_day: true,
                runtime: r.get("runtime"),
                status: (if have { "downloaded" } else if d > today { "upcoming" } else if !monitored { "unmonitored" } else { "missing" }).into(),
                monitored,
                poster: r.get("poster"),
                live: false,
            });
        }
    }
    out.sort_by(|x, y| x.start.cmp(&y.start).then_with(|| x.title.cmp(&y.title)));
    Ok(out)
}

async fn list(State(state): State<AppState>, user: User, Query(q): Query<Range>) -> AppResult<Json<Vec<CalendarEvent>>> {
    let viewer = crate::family::viewer(&state, &user).await?;
    let today = Utc::now().date_naive();
    let from = date(q.start.as_deref(), today - TimeDelta::days(7));
    let to = date(q.end.as_deref(), today + TimeDelta::days(28));
    if to <= from || (to - from).num_days() > 400 {
        return Err(bad("Pick a range of up to a year."));
    }
    Ok(Json(events(&state, &viewer, from, to, q.unmonitored).await?))
}

fn feed_urls(state: &AppState, token: &str) -> (String, String) {
    let base = state.settings.text("general.public_url").trim_end_matches('/').to_owned();
    (format!("{base}/feed/calendar/{token}.ics"), format!("{base}/feed/calendar/{token}.json"))
}

async fn feed_info(State(state): State<AppState>, user: User) -> AppResult<Json<CalendarFeed>> {
    let r: Option<(String, Option<String>)> = sqlx::query_as("SELECT created_at, last_used FROM calendar_feeds WHERE user_id = ?").bind(user.id).fetch_optional(&state.db).await?;
    Ok(Json(match r {
        Some((c, l)) => CalendarFeed { exists: true, created_at: Some(c), last_used: l, ..Default::default() },
        None => CalendarFeed::default(),
    }))
}

/// Makes (or replaces) this person's private feed address; the old one stops working.
async fn feed_new(State(state): State<AppState>, user: User) -> AppResult<Json<CalendarFeed>> {
    crate::family::viewer(&state, &user).await?;
    let token = new_token();
    let now = Utc::now().to_rfc3339();
    sqlx::query("INSERT INTO calendar_feeds (user_id, token_hash, created_at) VALUES (?, ?, ?) ON CONFLICT (user_id) DO UPDATE SET token_hash = excluded.token_hash, created_at = excluded.created_at, last_used = NULL")
        .bind(user.id)
        .bind(hash_token(&token))
        .bind(&now)
        .execute(&state.db)
        .await?;
    let (ics, json) = feed_urls(&state, &token);
    Ok(Json(CalendarFeed { ics: Some(ics), json: Some(json), exists: true, created_at: Some(now), last_used: None }))
}

async fn feed_delete(State(state): State<AppState>, user: User) -> AppResult<Json<()>> {
    sqlx::query("DELETE FROM calendar_feeds WHERE user_id = ?").bind(user.id).execute(&state.db).await?;
    Ok(Json(()))
}

/// iCal text escaping and 75-octet line folding (RFC 5545).
fn ics_text(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n")
}

fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut n = 0;
    for ch in line.chars() {
        let len = ch.len_utf8();
        if n + len > 75 {
            out.push_str("\r\n ");
            n = 1;
        }
        out.push(ch);
        n += len;
    }
    out.push_str("\r\n");
    out
}

pub fn ics(name: &str, events: &[CalendarEvent], base: &str) -> String {
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let mut out = String::new();
    for l in ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//Matinee//Calendar//EN", "CALSCALE:GREGORIAN", "METHOD:PUBLISH"] {
        out.push_str(&fold(l));
    }
    out.push_str(&fold(&format!("X-WR-CALNAME:{}", ics_text(name))));
    for e in events {
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&fold(&format!("UID:matinee-{}-{}-{}@matinee", e.kind, e.title_id, e.episode_id.unwrap_or(0))));
        out.push_str(&fold(&format!("DTSTAMP:{stamp}")));
        if e.all_day {
            let d = NaiveDate::parse_from_str(&e.start, "%Y-%m-%d").unwrap_or_default();
            out.push_str(&fold(&format!("DTSTART;VALUE=DATE:{}", d.format("%Y%m%d"))));
            out.push_str(&fold(&format!("DTEND;VALUE=DATE:{}", (d + TimeDelta::days(1)).format("%Y%m%d"))));
        } else if let Ok(s) = DateTime::parse_from_rfc3339(&e.start) {
            let s = s.with_timezone(&Utc);
            out.push_str(&fold(&format!("DTSTART:{}", s.format("%Y%m%dT%H%M%SZ"))));
            out.push_str(&fold(&format!("DTEND:{}", (s + TimeDelta::minutes(e.runtime.max(30))).format("%Y%m%dT%H%M%SZ"))));
        }
        out.push_str(&fold(&format!("SUMMARY:{}", ics_text(&format!("{} · {}", e.title, e.subtitle)))));
        let cat = match e.kind.as_str() {
            "episode" => "TV",
            "sports" => "Sports",
            _ => "Movies",
        };
        out.push_str(&fold(&format!("CATEGORIES:{cat}")));
        out.push_str(&fold(&format!("DESCRIPTION:{}", ics_text(match e.status.as_str() {
            "downloaded" => "On the drive",
            "missing" => "Not downloaded yet",
            "airing" => "On now",
            "unmonitored" => "Not monitored",
            _ => "Coming up",
        }))));
        if !base.is_empty() {
            out.push_str(&fold(&format!("URL:{base}/#title/{}", e.title_id)));
        }
        out.push_str("END:VEVENT\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FeedQuery {
    past_days: Option<i64>,
    future_days: Option<i64>,
    unmonitored: bool,
}

/// The private feed: `/feed/calendar/{token}.ics` or `.json` (no sign-in; the token is the key).
async fn feed(State(state): State<AppState>, Path(file): Path<String>, Query(q): Query<FeedQuery>) -> AppResult<Response> {
    let (token, ext) = file.rsplit_once('.').ok_or(AppError::NotFound)?;
    let row: Option<(i64, String)> = sqlx::query_as("SELECT u.id, u.role FROM calendar_feeds c JOIN users u ON u.id = c.user_id WHERE c.token_hash = ? AND u.disabled = 0")
        .bind(hash_token(token))
        .fetch_optional(&state.db)
        .await?;
    let (uid, role) = row.ok_or(AppError::NotFound)?;
    sqlx::query("UPDATE calendar_feeds SET last_used = ? WHERE user_id = ?").bind(Utc::now().to_rfc3339()).bind(uid).execute(&state.db).await?;
    let role: Role = serde_json::from_value(serde_json::Value::String(role)).map_err(|_| AppError::NotFound)?;
    let viewer = match role {
        Role::Guest => return Err(AppError::NotFound),
        Role::Kid => crate::family::Viewer { id: uid, kid: true, filter: Some(crate::family::allowed_sql(uid)), show_locked: false },
        _ => crate::family::Viewer { id: uid, kid: false, filter: None, show_locked: false },
    };
    let today = Utc::now().date_naive();
    let from = today - TimeDelta::days(q.past_days.unwrap_or(14).clamp(0, 365));
    let to = today + TimeDelta::days(q.future_days.unwrap_or(60).clamp(1, 365));
    let list = events(&state, &viewer, from, to, q.unmonitored).await?;
    match ext {
        "ics" => {
            let base = state.settings.text("general.public_url").trim_end_matches('/').to_owned();
            let name = format!("{} calendar", state.settings.text("general.server_name"));
            Ok(([(header::CONTENT_TYPE, "text/calendar; charset=utf-8")], ics(&name, &list, &base)).into_response())
        }
        "json" => Ok(Json(list).into_response()),
        _ => Err(AppError::NotFound),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/calendar", get(list))
        .route("/api/calendar/feed", get(feed_info).post(feed_new).delete(feed_delete))
        .route("/feed/calendar/{file}", get(feed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ics_format() {
        let e = CalendarEvent { kind: "episode".into(), title_id: 3, episode_id: Some(9), title: "Show, The".into(), subtitle: "S01E02 · Pilot; Part 2".into(), start: "2026-12-05T02:00:00+00:00".into(), runtime: 45, status: "upcoming".into(), ..Default::default() };
        let m = CalendarEvent { kind: "digital".into(), title_id: 4, title: "A Movie".into(), subtitle: "Digital release".into(), start: "2026-12-10".into(), all_day: true, ..Default::default() };
        let out = ics("Home calendar", &[e, m], "https://m.example");
        assert!(out.contains("DTSTART:20261205T020000Z\r\nDTEND:20261205T024500Z\r\n"));
        assert!(out.contains("SUMMARY:Show\\, The · S01E02 · Pilot\\; Part 2\r\n"));
        assert!(out.contains("DTSTART;VALUE=DATE:20261210\r\nDTEND;VALUE=DATE:20261211\r\n"));
        assert!(out.lines().all(|l| l.len() <= 75), "folded");
    }
}
