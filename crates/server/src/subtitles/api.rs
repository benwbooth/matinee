//! The subtitle routes: a title's subtitles, manual search, the tools
//! (shift, sync, clean, extract, delete), Wanted and the blacklist.

use super::files::{self, Offer, Video};
use super::text;
use crate::AppState;
use crate::auth::User;
use crate::error::{AppError, AppResult, bad};
use crate::events::EventInput;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::Utc;
use matinee_core::*;
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Offers shown in a manual search, so a pick can be downloaded (no open proxy).
static OFFERS: LazyLock<Mutex<HashMap<String, Offer>>> = LazyLock::new(Default::default);
/// What the last pass found missing.
pub static WANTED: LazyLock<Mutex<Vec<SubtitleWanted>>> = LazyLock::new(Default::default);

fn grown_up(user: &User) -> AppResult<()> {
    if matches!(user.role, Role::Kid | Role::Guest) { Err(AppError::Forbidden) } else { Ok(()) }
}

fn missing_text((lang, forced): &(String, bool)) -> String {
    if *forced { format!("{lang} (forced)") } else { lang.clone() }
}

async fn video(state: &AppState, file_id: i64) -> AppResult<Video> {
    files::videos(state, Some(file_id)).await?.into_iter().next().ok_or(AppError::NotFound)
}

async fn describe(state: &AppState, v: &Video, profile: &files::Profile) -> AppResult<FileSubtitles> {
    let (_, missing) = files::state_of(state, v, profile).await?;
    let mut have: Vec<SubtitleHave> = sqlx::query("SELECT id, path, language, hi, forced, provider, score, synced, manual FROM subtitle_files WHERE media_file_id = ? ORDER BY language, forced")
        .bind(v.file_id)
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .map(|r| SubtitleHave {
            id: Some(r.get("id")),
            language: r.get("language"),
            hi: r.get("hi"),
            forced: r.get("forced"),
            provider: r.get("provider"),
            score: r.get("score"),
            synced: r.get("synced"),
            manual: r.get("manual"),
            path: r.get("path"),
            ..Default::default()
        })
        .collect();
    if let Ok(p) = crate::stream::probe(state, v.file_id, &v.path).await {
        for (i, s) in &p.subs {
            let codec = crate::stream::sv(s, "codec_name");
            have.push(SubtitleHave {
                track: Some(*i as i64),
                language: files::lang3(&crate::stream::tag(s, "language")).unwrap_or_else(|| "und".into()),
                hi: crate::stream::disposition(s, "hearing_impaired"),
                forced: crate::stream::disposition(s, "forced"),
                embedded: true,
                image: crate::stream::is_image_sub(&codec),
                provider: codec,
                ..Default::default()
            });
        }
    }
    Ok(FileSubtitles { file_id: v.file_id, label: v.label.clone(), path: v.path.clone(), have, missing: missing.iter().map(missing_text).collect() })
}

/// Every video of a title with its subtitles.
async fn for_title(State(state): State<AppState>, user: User, Path(title): Path<i64>) -> AppResult<Json<Vec<FileSubtitles>>> {
    grown_up(&user)?;
    let profile = files::Profile::from(&state);
    let ids: Vec<i64> = sqlx::query_scalar("SELECT f.id FROM media_files f LEFT JOIN episodes e ON e.id = f.episode_id WHERE f.title_id = ? AND f.present = 1 ORDER BY e.season, e.number, f.path")
        .bind(title)
        .fetch_all(&state.db)
        .await?;
    let mut out = Vec::new();
    for id in ids {
        if let Some(v) = files::videos(&state, Some(id)).await?.into_iter().next() {
            out.push(describe(&state, &v, &profile).await?);
        }
    }
    Ok(Json(out))
}

/// Search now for what a video is missing.
async fn search_now(State(state): State<AppState>, user: User, Path(file): Path<i64>) -> AppResult<Json<String>> {
    grown_up(&user)?;
    let v = video(&state, file).await?;
    let (_, missing) = files::state_of(&state, &v, &files::Profile::from(&state)).await?;
    if missing.is_empty() {
        return Ok(Json("Nothing missing.".into()));
    }
    let n = files::fill(&state, &v, &missing).await.map_err(|e| bad(format!("{e:#}")))?;
    Ok(Json(if n == 0 { "Nothing good enough found; Matinee keeps looking.".into() } else { format!("Saved {n} subtitle{}.", if n == 1 { "" } else { "s" }) }))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct OfferQuery {
    lang: String,
}

/// Every offer for a language, scores and matches shown (Bazarr's manual search).
async fn offers(State(state): State<AppState>, user: User, Path(file): Path<i64>, Query(q): Query<OfferQuery>) -> AppResult<Json<Vec<SubtitleOffer>>> {
    grown_up(&user)?;
    let v = video(&state, file).await?;
    let langs = match files::lang3(&q.lang) {
        Some(l) => vec![l],
        None => files::Profile::from(&state).languages,
    };
    let found = files::search(&state, &v, &langs, true).await.map_err(|e| bad(format!("{e:#}")))?;
    let min = state.settings.number(if v.episode.is_some() { "subtitles.min_score_episodes" } else { "subtitles.min_score_movies" });
    let mut cache = OFFERS.lock().unwrap();
    Ok(Json(
        found
            .into_iter()
            .take(80)
            .map(|o| {
                let key = format!("{file}:{}:{}", o.provider, o.id);
                let out = SubtitleOffer {
                    key: key.clone(),
                    provider: o.provider.clone(),
                    language: o.language.clone(),
                    release: o.release.clone(),
                    hi: o.hi,
                    forced: o.forced,
                    hash: o.hash,
                    score: o.score,
                    matches: o.matches.names().into_iter().map(str::to_owned).collect(),
                    uploader: o.uploader.clone(),
                    below_minimum: o.score < min,
                };
                cache.insert(key, o);
                out
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct Pick {
    key: String,
}

async fn download(State(state): State<AppState>, user: User, Path(file): Path<i64>, Json(p): Json<Pick>) -> AppResult<Json<String>> {
    grown_up(&user)?;
    let o = OFFERS.lock().unwrap().get(&p.key).cloned().ok_or_else(|| bad("Search again; that result has expired."))?;
    if !p.key.starts_with(&format!("{file}:")) {
        return Err(AppError::NotFound);
    }
    let v = video(&state, file).await?;
    files::save(&state, &v, &o, o.forced, true).await.map_err(|e| bad(format!("{e:#}")))?;
    Ok(Json(format!("Saved {} subtitles ({}%).", super::language_name(&o.language), o.score)))
}

#[derive(Deserialize)]
struct Extract {
    track: usize,
}

/// A text track inside the video, saved as a file next to it.
async fn extract(State(state): State<AppState>, user: User, Path(file): Path<i64>, Json(x): Json<Extract>) -> AppResult<Json<String>> {
    grown_up(&user)?;
    let v = video(&state, file).await?;
    let p = crate::stream::probe(&state, file, &v.path).await?;
    let s = p.subs.iter().find(|(i, _)| *i == x.track).map(|(_, s)| s.clone()).ok_or(AppError::NotFound)?;
    if crate::stream::is_image_sub(&crate::stream::sv(&s, "codec_name")) {
        return Err(bad("That's a picture subtitle; only text tracks can be saved as a file."));
    }
    let lang = files::lang3(&crate::stream::tag(&s, "language")).unwrap_or_else(|| "und".into());
    let forced = crate::stream::disposition(&s, "forced");
    let hi = crate::stream::disposition(&s, "hearing_impaired");
    let path = v.path.clone();
    let cues = tokio::task::spawn_blocking(move || super::sync::embedded_cues(&path, x.track)).await.map_err(anyhow::Error::from)??;
    if cues.is_empty() {
        return Err(bad("That track has no lines."));
    }
    let dest = files::sidecar_name(std::path::Path::new(&v.path), &lang, hi, forced, "srt");
    tokio::fs::write(&dest, text::write_srt(&cues)).await.map_err(anyhow::Error::from)?;
    sqlx::query("INSERT INTO subtitle_files (media_file_id, path, language, hi, forced, provider, manual, added_at) VALUES (?, ?, ?, ?, ?, 'extracted', 1, ?) ON CONFLICT (path) DO UPDATE SET provider = 'extracted'")
        .bind(file)
        .bind(dest.to_string_lossy().as_ref())
        .bind(&lang)
        .bind(hi)
        .bind(forced)
        .bind(Utc::now().to_rfc3339())
        .execute(&state.db)
        .await?;
    Ok(Json(format!("Saved as {}", dest.file_name().unwrap_or_default().to_string_lossy())))
}

async fn saved(state: &AppState, id: i64) -> AppResult<(String, i64)> {
    let r = sqlx::query("SELECT path, media_file_id FROM subtitle_files WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    Ok((r.get("path"), r.get("media_file_id")))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct OffsetQuery {
    offset: f64,
    /// For an HLS subtitle playlist (iOS): the timestamp map AVPlayer wants.
    #[serde(default)]
    hls: bool,
}

/// A saved subtitle as WebVTT, for the player.
async fn vtt(State(state): State<AppState>, _user: User, Path(id): Path<String>, Query(q): Query<OffsetQuery>) -> AppResult<Response> {
    let id: i64 = id.trim_end_matches(".vtt").parse().map_err(|_| AppError::NotFound)?;
    let (path, _) = saved(&state, id).await?;
    let raw = tokio::fs::read(&path).await.map_err(|_| AppError::NotFound)?;
    let body = text::decode(&raw);
    let cues = files::cues_of(&body);
    let mut out = String::from("WEBVTT\n\n");
    for c in cues {
        let s = |ms: i64| {
            let ms = ms.max(0);
            format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
        };
        out.push_str(&format!("{} --> {}\n{}\n\n", s(c.start_ms), s(c.end_ms), c.text));
    }
    let out = if q.offset > 0.0 { crate::stream::shift_vtt(&out, q.offset) } else { out };
    let out = if q.hls { crate::stream::hls_vtt(&out) } else { out };
    Ok(([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], out).into_response())
}

async fn preview(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Response> {
    grown_up(&user)?;
    let (path, _) = saved(&state, id).await?;
    let raw = tokio::fs::read(&path).await.map_err(|_| AppError::NotFound)?;
    Ok(([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], text::decode(&raw)).into_response())
}

#[derive(Deserialize)]
struct Shift {
    ms: i64,
}

/// Moves every line (the player's offset, saved to the file).
async fn shift(State(state): State<AppState>, user: User, Path(id): Path<i64>, Json(s): Json<Shift>) -> AppResult<Json<String>> {
    grown_up(&user)?;
    let (path, _) = saved(&state, id).await?;
    let body = text::decode(&tokio::fs::read(&path).await.map_err(anyhow::Error::from)?);
    tokio::fs::write(&path, text::shift(&body, s.ms)).await.map_err(anyhow::Error::from)?;
    record(&state, id, "subtitles.shifted", &format!("Moved {path} by {:+.2} s", s.ms as f64 / 1000.0)).await;
    Ok(Json(format!("Moved by {:+.2} s.", s.ms as f64 / 1000.0)))
}

async fn sync_now(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<String>> {
    grown_up(&user)?;
    let (_, file) = saved(&state, id).await?;
    let v = video(&state, file).await?;
    let m = super::sync::sync_file(&state, &v, id).await.map_err(|e| bad(format!("Couldn't sync: {e:#}")))?;
    record(&state, id, "subtitles.synced", &format!("Synced subtitles for {} {}: {m}", v.title, v.label)).await;
    Ok(Json(format!("Done: {m}.")))
}

#[derive(Deserialize)]
struct Fix {
    /// hi (remove sound descriptions) or common (tidy)
    what: String,
}

async fn fix(State(state): State<AppState>, user: User, Path(id): Path<i64>, Json(f): Json<Fix>) -> AppResult<Json<String>> {
    grown_up(&user)?;
    let (path, _) = saved(&state, id).await?;
    let body = text::decode(&tokio::fs::read(&path).await.map_err(anyhow::Error::from)?);
    if text::format_of(&body) == "ass" {
        return Err(bad("Clean-ups work on SubRip subtitles only."));
    }
    let cues = text::parse_srt(&body);
    let cues = if f.what == "hi" { text::remove_hi(cues) } else { text::common_fixes(cues) };
    tokio::fs::write(&path, text::write_srt(&cues)).await.map_err(anyhow::Error::from)?;
    Ok(Json("Done.".into()))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DeleteQuery {
    blacklist: bool,
}

/// Deletes a subtitle file; with `blacklist`, that subtitle is never taken again (and another is looked for).
async fn remove(State(state): State<AppState>, user: User, Path(id): Path<i64>, Query(q): Query<DeleteQuery>) -> AppResult<Json<String>> {
    grown_up(&user)?;
    let r = sqlx::query("SELECT path, media_file_id, language, provider, provider_id FROM subtitle_files WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let (path, file): (String, i64) = (r.get("path"), r.get("media_file_id"));
    match tokio::fs::remove_file(&path).await {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(anyhow::anyhow!("couldn't delete {path}: {e}").into()),
    }
    sqlx::query("DELETE FROM subtitle_files WHERE id = ?").bind(id).execute(&state.db).await?;
    let provider_id: Option<String> = r.get("provider_id");
    if q.blacklist
        && let Some(pid) = provider_id
    {
        sqlx::query("INSERT OR IGNORE INTO subtitle_blacklist (provider, provider_id, media_file_id, language, reason, at) VALUES (?, ?, ?, ?, 'Removed by hand', ?)")
            .bind(r.get::<String, _>("provider"))
            .bind(pid)
            .bind(file)
            .bind(r.get::<String, _>("language"))
            .bind(Utc::now().to_rfc3339())
            .execute(&state.db)
            .await?;
        // And look for another straight away.
        sqlx::query("DELETE FROM subtitle_searches WHERE media_file_id = ?").bind(file).execute(&state.db).await?;
        let st = state.clone();
        tokio::spawn(async move {
            if let Ok(v) = video(&st, file).await
                && let Ok((_, missing)) = files::state_of(&st, &v, &files::Profile::from(&st)).await
            {
                let _ = files::fill(&st, &v, &missing).await;
            }
        });
    }
    record(&state, id, "subtitles.deleted", &format!("Deleted {path}{}", if q.blacklist { " and blacklisted it" } else { "" })).await;
    Ok(Json("Deleted.".into()))
}

async fn record(state: &AppState, id: i64, kind: &str, msg: &str) {
    state.events.emit(EventInput::new(kind, Level::Info, "subtitles", msg.to_owned()).data(json!({ "subtitle_id": id }))).await;
}

async fn wanted(State(_state): State<AppState>, user: User) -> AppResult<Json<Vec<SubtitleWanted>>> {
    grown_up(&user)?;
    Ok(Json(WANTED.lock().unwrap().clone()))
}

async fn blacklist(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<SubtitleBlacklisted>>> {
    grown_up(&user)?;
    let rows = sqlx::query(
        "SELECT b.id, b.provider, b.provider_id, b.language, b.reason, b.at, COALESCE(t.title, '') AS title
         FROM subtitle_blacklist b LEFT JOIN media_files f ON f.id = b.media_file_id LEFT JOIN titles t ON t.id = f.title_id ORDER BY b.id DESC",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| SubtitleBlacklisted { id: r.get("id"), provider: r.get("provider"), provider_id: r.get("provider_id"), language: r.get("language"), reason: r.get("reason"), at: r.get("at"), title: r.get("title") })
            .collect(),
    ))
}

async fn unblacklist(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<()>> {
    grown_up(&user)?;
    sqlx::query("DELETE FROM subtitle_blacklist WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(Json(()))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/subtitles/title/{id}", get(for_title))
        .route("/api/subtitles/file/{id}/search", post(search_now))
        .route("/api/subtitles/file/{id}/offers", get(offers))
        .route("/api/subtitles/file/{id}/download", post(download))
        .route("/api/subtitles/file/{id}/extract", post(extract))
        .route("/api/subtitles/saved/{id}", delete(remove))
        .route("/api/subtitles/saved/{id}/vtt", get(vtt))
        .route("/api/subtitles/saved/{id}/text", get(preview))
        .route("/api/subtitles/saved/{id}/shift", post(shift))
        .route("/api/subtitles/saved/{id}/sync", post(sync_now))
        .route("/api/subtitles/saved/{id}/fix", post(fix))
        .route("/api/subtitles/wanted", get(wanted))
        .route("/api/subtitles/blacklist", get(blacklist))
        .route("/api/subtitles/blacklist/{id}", delete(unblacklist))
}
