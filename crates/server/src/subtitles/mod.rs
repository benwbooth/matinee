//! Online subtitles: found for whatever is playing (a file on the drive, a
//! debrid link or a torrent still downloading), so streams have subtitles
//! right away. Provider: OpenSubtitles through the endpoint Stremio's
//! built-in subtitles use (no account; matches by file hash and release).

pub mod api;
pub mod files;
pub mod score;
pub mod sync;
pub mod text;
pub mod whisper;

use crate::auth::User;
use crate::error::{bad, AppError, AppResult};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use matinee_core::*;
use serde::Deserialize;
use serde_json::Value;
use sqlx::Row;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

pub(crate) const OS_BASE: &str = "https://opensubtitles-v3.strem.io";

/// Downloads we've offered, by id (only these can be fetched: no open proxy).
static OFFERED: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

/// Subtitle sites, directly: only torrent traffic goes through the VPN.
pub(crate) fn http(_state: &AppState) -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder().user_agent(crate::indexers::USER_AGENT).timeout(Duration::from_secs(20)).build()?)
}

/// The OpenSubtitles hash: size plus the 64-bit little-endian sums of the first and last 64 KB.
pub fn os_hash(size: u64, head: &[u8], tail: &[u8]) -> String {
    let mut h = size;
    for chunk in [head, tail] {
        for w in chunk.chunks_exact(8) {
            h = h.wrapping_add(u64::from_le_bytes(w.try_into().unwrap()));
        }
    }
    format!("{h:016x}")
}

const BLOCK: u64 = 65536;

/// Hash and size of a local file.
pub(crate) async fn hash_local(path: &str) -> anyhow::Result<(String, u64)> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let mut f = tokio::fs::File::open(path).await?;
    let size = f.metadata().await?.len();
    let mut head = vec![0u8; BLOCK.min(size) as usize];
    f.read_exact(&mut head).await?;
    let mut tail = vec![0u8; BLOCK.min(size) as usize];
    f.seek(std::io::SeekFrom::Start(size.saturating_sub(BLOCK))).await?;
    f.read_exact(&mut tail).await?;
    Ok((os_hash(size, &head, &tail), size))
}

/// Hash and size over HTTP with two range reads (debrid link, or our torrent feed).
async fn hash_url(url: &str) -> anyhow::Result<(String, u64)> {
    let c = reqwest::Client::builder().timeout(Duration::from_secs(90)).build()?;
    let first = c.get(url).header(header::RANGE, format!("bytes=0-{}", BLOCK - 1)).send().await?;
    let size: u64 = first
        .headers()
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next())
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| anyhow::anyhow!("the stream didn't say its size"))?;
    let head = first.bytes().await?;
    let tail = c.get(url).header(header::RANGE, format!("bytes={}-{}", size.saturating_sub(BLOCK), size - 1)).send().await?.bytes().await?;
    Ok((os_hash(size, &head, &tail), size))
}

/// ISO 639-2/B codes OpenSubtitles uses → readable names.
pub(crate) fn language_name(code: &str) -> &str {
    match code {
        "eng" => "English",
        "spa" | "spn" => "Spanish",
        "fre" => "French",
        "ger" => "German",
        "ita" => "Italian",
        "por" | "pob" => "Portuguese",
        "dut" => "Dutch",
        "swe" => "Swedish",
        "dan" => "Danish",
        "nor" => "Norwegian",
        "fin" => "Finnish",
        "pol" => "Polish",
        "rus" => "Russian",
        "jpn" => "Japanese",
        "kor" => "Korean",
        "chi" | "zho" => "Chinese",
        "ara" => "Arabic",
        "heb" => "Hebrew",
        "hin" => "Hindi",
        "tur" => "Turkish",
        "gre" | "ell" => "Greek",
        other => other,
    }
}

#[derive(Deserialize)]
struct SearchQuery {
    /// A stream session (debrid or torrent, or a transcode of a drive file).
    session: Option<String>,
    /// A file on the drive (direct play has no session).
    file_id: Option<i64>,
}

/// Subtitles for what's playing, best first, in the household's languages.
async fn search(State(state): State<AppState>, user: User, q: Query<SearchQuery>) -> AppResult<Json<Vec<MediaTrack>>> {
    if matches!(user.role, Role::Kid | Role::Guest) {
        return Err(AppError::Forbidden);
    }
    // What is it, and which file?
    let (title_id, episode_id, hashed, filename) = if let Some(s) = q.session.as_deref().and_then(|id| state.sessions.get(id)) {
        let name = s.torrent.as_ref().map(|t| t.name.clone()).or_else(|| s.remote.as_deref().map(|u| u.split('?').next().unwrap_or(u).rsplit('/').next().unwrap_or("").to_owned())).unwrap_or_default();
        let hashed = match &s.remote {
            Some(url) => hash_url(url).await.ok(),
            None => None,
        };
        (s.title_id, s.episode_id, hashed, name)
    } else if let Some(f) = q.file_id {
        let r = sqlx::query("SELECT path, title_id, episode_id FROM media_files WHERE id = ?").bind(f).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
        let path: String = r.get("path");
        (r.get("title_id"), r.get("episode_id"), hash_local(&path).await.ok(), path.rsplit('/').next().unwrap_or("").to_owned())
    } else {
        return Err(bad("Say what's playing."));
    };
    let title_id = match (title_id, episode_id) {
        (Some(t), _) => Some(t),
        (None, Some(e)) => sqlx::query_scalar("SELECT title_id FROM episodes WHERE id = ?").bind(e).fetch_optional(&state.db).await?,
        _ => None,
    };
    let Some(title_id) = title_id else { return Ok(Json(Vec::new())) };
    let Some(imdb) = sqlx::query_scalar::<_, String>("SELECT value FROM external_ids WHERE title_id = ? AND kind = 'imdb'").bind(title_id).fetch_optional(&state.db).await? else {
        return Ok(Json(Vec::new()));
    };
    let (kind, id) = match episode_id {
        Some(e) => {
            let (s, n): (i64, i64) = sqlx::query_as("SELECT season, number FROM episodes WHERE id = ?").bind(e).fetch_one(&state.db).await?;
            ("series", format!("{imdb}:{s}:{n}"))
        }
        None => ("movie", imdb),
    };
    let mut extra = Vec::new();
    if let Some((h, size)) = &hashed {
        extra.push(format!("videoHash={h}"));
        extra.push(format!("videoSize={size}"));
    }
    if !filename.is_empty() {
        extra.push(format!("filename={}", url::form_urlencoded::byte_serialize(filename.as_bytes()).collect::<String>()));
    }
    let url = if extra.is_empty() { format!("{OS_BASE}/subtitles/{kind}/{id}.json") } else { format!("{OS_BASE}/subtitles/{kind}/{id}/{}.json", extra.join("&")) };
    let reply: Value = http(&state)?.get(&url).send().await.map_err(|e| bad(format!("Can't reach OpenSubtitles ({})", e.without_url())))?.json().await.map_err(|e| bad(format!("OpenSubtitles answered oddly: {e}")))?;
    let mut langs: Vec<String> = state.settings.list("subtitles.languages");
    // The person's own subtitle language too, if the server's list lacks it.
    let mine = crate::stream::wanted_subtitles(&state, user.id).await;
    if !langs.is_empty() && !mine.is_empty() && !langs.contains(&mine) {
        langs.push(mine);
    }
    let release = crate::indexers::release::parse(&filename);
    let mut found: Vec<(i64, MediaTrack)> = Vec::new();
    let mut offered = OFFERED.lock().unwrap();
    for (n, s) in reply.get("subtitles").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let str_of = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let (id, link, lang) = (str_of("id"), str_of("url"), str_of("lang"));
        if id.is_empty() || !link.starts_with("https://") || (!langs.is_empty() && !langs.contains(&lang)) {
            continue;
        }
        let name = str_of("movieReleaseName");
        // Best first: a hash match, then the same release group and source, then order given.
        let p = crate::indexers::release::parse(&name);
        let mut score = -(n as i64);
        if str_of("m") == "h" {
            score += 10_000;
        }
        if !release.group.is_empty() && p.group.eq_ignore_ascii_case(&release.group) {
            score += 1_000;
        }
        if !release.source.is_empty() && p.source == release.source {
            score += 200;
        }
        if release.resolution > 0 && p.resolution == release.resolution {
            score += 100;
        }
        let hearing = name.to_lowercase().contains("sdh") || name.to_lowercase().contains(".hi.");
        offered.insert(format!("os-{id}"), link);
        found.push((
            score,
            MediaTrack {
                index: 0,
                language: lang.clone(),
                title: format!("{} · {}{}", language_name(&lang), if name.is_empty() { "OpenSubtitles".to_owned() } else { name.clone() }, if hearing { " · SDH" } else { "" }),
                codec: if score >= 10_000 { "exact match".into() } else { "online".into() },
                channels: None,
                default: false,
                forced: false,
                url: Some(format!("/api/subtitles/online/os-{id}")),
                image: false,
            },
        ));
    }
    drop(offered);
    found.sort_by_key(|(s, _)| -s);
    // A handful per language is plenty.
    let mut per_lang: HashMap<String, usize> = HashMap::new();
    let out: Vec<MediaTrack> = found
        .into_iter()
        .filter(|(_, t)| {
            let n = per_lang.entry(t.language.clone()).or_default();
            *n += 1;
            *n <= 6
        })
        .enumerate()
        .map(|(i, (_, mut t))| {
            t.index = 1000 + i;
            t
        })
        .collect();
    Ok(Json(out))
}

#[derive(Deserialize, Default)]
struct OffsetQuery {
    #[serde(default)]
    offset: f64,
}

fn cache_path(state: &AppState, id: &str) -> PathBuf {
    state.config.data_dir.join("subtitles").join("online").join(format!("{id}.vtt"))
}

/// SRT → WebVTT (timestamps use a dot; numbering lines are harmless).
pub fn srt_to_vtt(srt: &str) -> String {
    let body = srt.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let re = regex::Regex::new(r"(\d{2}:\d{2}:\d{2}),(\d{3})").unwrap();
    format!("WEBVTT\n\n{}", re.replace_all(&body, "$1.$2"))
}

/// An online subtitle as WebVTT (downloaded once, then cached).
async fn online(State(state): State<AppState>, user: User, Path(id): Path<String>, q: Query<OffsetQuery>) -> AppResult<Response> {
    if matches!(user.role, Role::Kid | Role::Guest) {
        return Err(AppError::Forbidden);
    }
    let id = id.trim_end_matches(".vtt").to_owned();
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::NotFound);
    }
    let cache = cache_path(&state, &id);
    if tokio::fs::metadata(&cache).await.is_err() {
        let link = OFFERED.lock().unwrap().get(&id).cloned().ok_or(AppError::NotFound)?;
        let bytes = http(&state)?.get(&link).send().await.map_err(|e| bad(format!("Can't download the subtitle ({})", e.without_url())))?.bytes().await.map_err(anyhow::Error::from)?;
        let text = match std::str::from_utf8(&bytes) {
            Ok(t) => t.to_owned(),
            Err(_) => encoding_rs::WINDOWS_1252.decode(&bytes).0.into_owned(),
        };
        let vtt = if text.trim_start_matches('\u{feff}').starts_with("WEBVTT") { text } else { srt_to_vtt(&text) };
        tokio::fs::create_dir_all(cache.parent().unwrap()).await?;
        let tmp = cache.with_extension("part");
        tokio::fs::write(&tmp, vtt).await?;
        tokio::fs::rename(&tmp, &cache).await?;
    }
    let body = tokio::fs::read_to_string(&cache).await?;
    let body = if q.offset > 0.0 { crate::stream::shift_vtt(&body, q.offset) } else { body };
    Ok(([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], body).into_response())
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/subtitles/search", get(search)).route("/api/subtitles/online/{id}", get(online)).merge(api::routes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_and_vtt() {
        // Known value: 8 zero bytes each end, size 100 → hash is the size.
        assert_eq!(os_hash(100, &[0; 8], &[0; 8]), "0000000000000064");
        assert_eq!(os_hash(0, &1u64.to_le_bytes(), &2u64.to_le_bytes()), "0000000000000003");
        let v = srt_to_vtt("1\r\n00:00:01,500 --> 00:00:03,000\r\nHello\r\n");
        assert!(v.starts_with("WEBVTT\n\n1\n00:00:01.500 --> 00:00:03.000\nHello"));
    }
}
