//! Playback for Jellyfin apps: PlaybackInfo (the app's device profile turned
//! into Matinee's playback decision), direct streams, HLS from Matinee's
//! transcoder, subtitles, and progress reports.
//!
//! A transcode's PlaySessionId is Matinee's stream session id; its segments
//! are served at /videos/{id}/hls/{session}/… (the session id is the key, as
//! Jellyfin's own segment URLs carry no token).

use super::{grown_up, Jf, Jid, Params};
use crate::error::{AppError, AppResult};
use crate::stream::{disposition, sv, tag};
use crate::AppState;
use axum::extract::{Path, Request, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use matinee_core::*;
use serde_json::{json, Value};
use sqlx::Row;
use tower::ServiceExt;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/items/{id}/playbackinfo", get(playback_info_get).post(playback_info_post))
        .route("/videos/{id}/stream", get(stream_file).head(stream_file))
        .route("/videos/{id}/stream.{ext}", get(stream_file_ext).head(stream_file_ext))
        .route("/videos/{id}/master.m3u8", get(master))
        .route("/videos/{id}/main.m3u8", get(master))
        .route("/videos/{id}/hls/{session}/{name}", get(hls))
        .route("/videos/{id}/{msid}/subtitles/{index}/stream.{fmt}", get(subtitle))
        .route("/videos/{id}/{msid}/subtitles/{index}/{ticks}/stream.{fmt}", get(subtitle_at))
        .route("/videos/activeencodings", delete(stop_encoding))
        .route("/sessions/playing", post(playing))
        .route("/sessions/playing/progress", post(playing))
        .route("/sessions/playing/ping", post(super::no_content))
        .route("/sessions/playing/stopped", post(stopped))
}

/// The file behind an item (or a media source id).
async fn file_for(state: &AppState, id: &str, msid: Option<&str>) -> AppResult<(i64, String, Option<i64>, Option<i64>)> {
    let pick = |sql: &'static str, v: i64| async move {
        sqlx::query(sql).bind(v).fetch_optional(&state.db).await.map_err(AppError::from)
    };
    let row = match msid.and_then(Jid::parse).or_else(|| Jid::parse(id)) {
        Some(Jid::File(f)) => pick("SELECT id, path, title_id, episode_id FROM media_files WHERE id = ? AND present = 1", f).await?,
        Some(Jid::Episode(e)) => pick("SELECT id, path, title_id, episode_id FROM media_files WHERE episode_id = ? AND present = 1 ORDER BY size DESC LIMIT 1", e).await?,
        Some(Jid::Title(t)) => pick("SELECT id, path, title_id, episode_id FROM media_files WHERE title_id = ? AND episode_id IS NULL AND present = 1 ORDER BY size DESC LIMIT 1", t).await?,
        _ => None,
    };
    let r = row.ok_or(AppError::NotFound)?;
    Ok((r.get("id"), r.get("path"), r.get("title_id"), r.get("episode_id")))
}

fn container_of(format: &str, path: &str) -> String {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    if !ext.is_empty() && ext.len() <= 4 {
        return ext;
    }
    match format.split(',').next().unwrap_or("") {
        "matroska" => "mkv".into(),
        "mov" => "mp4".into(),
        f => f.into(),
    }
}

fn range_type(s: &Value) -> (&'static str, &'static str) {
    let transfer = sv(s, "color_transfer");
    let dovi = s.get("side_data_list").and_then(Value::as_array).is_some_and(|l| l.iter().any(|d| sv(d, "side_data_type").contains("DOVI")));
    match (dovi, transfer.as_str()) {
        (true, _) => ("HDR", "DOVI"),
        (_, "smpte2084") => ("HDR", "HDR10"),
        (_, "arib-std-b67") => ("HDR", "HLG"),
        _ => ("SDR", "SDR"),
    }
}

fn join_title(parts: &[String]) -> String {
    parts.iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" - ")
}

/// A MediaSource (streams and all) for a file, from its probe.
pub async fn media_source(state: &AppState, file_id: i64, item_id: &str) -> AppResult<Value> {
    let r = sqlx::query("SELECT path, size FROM media_files WHERE id = ?").bind(file_id).fetch_one(&state.db).await?;
    let path: String = r.get("path");
    let size: i64 = r.get("size");
    let p = crate::stream::probe(state, file_id, &path).await?;
    let raw: Value = sqlx::query_scalar::<_, Option<String>>("SELECT probe FROM media_files WHERE id = ?").bind(file_id).fetch_one(&state.db).await?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    let streams = raw.get("streams").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    let (mut default_audio, mut default_sub) = (None::<i64>, -1i64);
    for st in &streams {
        let index = st.get("index").and_then(Value::as_i64).unwrap_or(0);
        let kind = sv(st, "codec_type");
        let codec = sv(st, "codec_name");
        let lang = tag(st, "language");
        let title = tag(st, "title");
        let default = disposition(st, "default");
        let forced = disposition(st, "forced");
        let lang_name = if lang.is_empty() || lang == "und" { String::new() } else { lang.to_uppercase() };
        match kind.as_str() {
            "video" if !disposition(st, "attached_pic") => {
                let (range, range_kind) = range_type(st);
                let w = st.get("width").and_then(Value::as_i64).unwrap_or(0);
                let h = st.get("height").and_then(Value::as_i64).unwrap_or(0);
                out.push(json!({
                    "Codec": codec, "Type": "Video", "Index": index, "Width": w, "Height": h, "IsDefault": default, "IsForced": false,
                    "IsInterlaced": false, "IsAVC": codec == "h264", "BitDepth": if sv(st, "pix_fmt").contains("10") { 10 } else { 8 },
                    "PixelFormat": sv(st, "pix_fmt"), "Profile": sv(st, "profile"), "Level": st.get("level").and_then(Value::as_i64).unwrap_or(0),
                    "VideoRange": range, "VideoRangeType": range_kind, "ColorTransfer": sv(st, "color_transfer"), "ColorPrimaries": sv(st, "color_primaries"),
                    "ColorSpace": sv(st, "color_space"), "AspectRatio": sv(st, "display_aspect_ratio"), "TimeBase": sv(st, "time_base"),
                    "RealFrameRate": 24, "AverageFrameRate": 24, "IsExternal": false, "IsTextSubtitleStream": false, "SupportsExternalStream": false,
                    "IsHearingImpaired": false, "DisplayTitle": format!("{} {} {}", if h >= 2000 || w >= 3800 { "4K" } else if h >= 1000 || w >= 1900 { "1080p" } else if h >= 700 || w >= 1260 { "720p" } else { "SD" }, codec.to_uppercase(), if range_kind != "SDR" { range_kind } else { "" }).trim().to_owned(),
                }));
            }
            "audio" => {
                let ch = st.get("channels").and_then(Value::as_i64).unwrap_or(2);
                if default_audio.is_none() || default {
                    if default_audio.is_none() || (default && !out.iter().any(|s| s["Type"] == "Audio" && s["IsDefault"] == true)) {
                        default_audio = Some(index);
                    }
                }
                let layout = match ch { 1 => "Mono", 2 => "Stereo", 6 => "5.1", 8 => "7.1", _ => "" };
                let audio_title = join_title(&[lang_name.clone(), codec.to_uppercase(), layout.to_owned(), if default { "Default".into() } else { String::new() }]);
                out.push(json!({
                    "Codec": codec, "Type": "Audio", "Index": index, "Language": lang, "Title": title, "Channels": ch, "ChannelLayout": layout.to_lowercase(),
                    "SampleRate": sv(st, "sample_rate").parse::<i64>().unwrap_or(48000), "BitRate": sv(st, "bit_rate").parse::<i64>().unwrap_or(0),
                    "IsDefault": default, "IsForced": forced, "IsExternal": false, "IsTextSubtitleStream": false, "SupportsExternalStream": false, "IsInterlaced": false,
                    "IsHearingImpaired": false,
                    "DisplayTitle": audio_title,
                }));
            }
            "subtitle" => {
                let text = !crate::stream::is_image_sub(&codec);
                if default && default_sub < 0 {
                    default_sub = index;
                }
                let hi = disposition(st, "hearing_impaired") || title.to_lowercase().contains("sdh");
                let sub_title = join_title(&[lang_name.clone(), title.clone(), if forced { "Forced".into() } else { String::new() }, codec.to_uppercase()]);
                out.push(json!({
                    "Codec": codec, "Type": "Subtitle", "Index": index, "Language": lang, "Title": title, "IsDefault": default, "IsForced": forced,
                    "IsHearingImpaired": hi, "IsExternal": false, "IsTextSubtitleStream": text, "SupportsExternalStream": text, "IsInterlaced": false,
                    "LocalizedDefault": "Default", "LocalizedForced": "Forced", "LocalizedExternal": "External",
                    "DisplayTitle": sub_title,
                }));
            }
            _ => {}
        }
    }
    // Jellyfin's convention: the main media source has the item's own id.
    let msid = item_id.to_owned();
    Ok(json!({
        "Protocol": "File", "Id": msid, "Path": path, "Type": "Default", "Container": container_of(&p.format, &path), "Size": size,
        "Name": path.rsplit('/').next().unwrap_or(""), "IsRemote": false, "ETag": super::items::etag(&format!("{item_id}{size}")),
        "RunTimeTicks": (p.duration * 10_000_000.0) as i64, "ReadAtNativeFramerate": false, "IgnoreDts": false, "IgnoreIndex": false, "GenPtsInput": false,
        "SupportsTranscoding": true, "SupportsDirectStream": true, "SupportsDirectPlay": true, "IsInfiniteStream": false,
        "UseMostCompatibleTranscodingProfile": false, "RequiresOpening": false, "RequiresClosing": false, "RequiresLooping": false,
        "SupportsProbing": true, "VideoType": "VideoFile", "MediaStreams": out, "MediaAttachments": [], "Formats": [], "Bitrate": p.bitrate,
        "RequiredHttpHeaders": {}, "TranscodingSubProtocol": "http", "DefaultAudioStreamIndex": default_audio.unwrap_or(-1),
        "DefaultSubtitleStreamIndex": default_sub, "HasSegments": false,
    }))
}

/// What the app can play, from its DeviceProfile (no profile: everything).
fn caps_of(profile: Option<&Value>) -> ClientCaps {
    let Some(profile) = profile.filter(|p| p.is_object()) else {
        return ClientCaps { h264: true, hevc: true, av1: true, vp9: true, aac: true, ac3: true, eac3: true, opus: true, flac: true, hdr: true, mkv: true, max_height: 2160, max_bitrate: 0 };
    };
    let mut c = ClientCaps { max_height: 2160, ..Default::default() };
    let lists = |v: &Value, k: &str| -> Vec<String> { v.get(k).and_then(Value::as_str).unwrap_or("").split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect() };
    for d in profile.get("DirectPlayProfiles").and_then(Value::as_array).into_iter().flatten() {
        if d.get("Type").and_then(Value::as_str).is_some_and(|t| t != "Video") {
            continue;
        }
        let containers = lists(d, "Container");
        if containers.is_empty() || containers.iter().any(|x| x == "mkv" || x == "matroska") {
            c.mkv = true;
        }
        let video = lists(d, "VideoCodec");
        let any_v = video.is_empty();
        c.h264 |= any_v || video.iter().any(|v| v == "h264" || v == "avc");
        c.hevc |= any_v || video.iter().any(|v| v == "hevc" || v == "h265");
        c.av1 |= any_v || video.iter().any(|v| v == "av1");
        c.vp9 |= any_v || video.iter().any(|v| v == "vp9");
        let audio = lists(d, "AudioCodec");
        let any_a = audio.is_empty();
        c.aac |= any_a || audio.iter().any(|a| a == "aac");
        c.ac3 |= any_a || audio.iter().any(|a| a == "ac3");
        c.eac3 |= any_a || audio.iter().any(|a| a == "eac3");
        c.opus |= any_a || audio.iter().any(|a| a == "opus");
        c.flac |= any_a || audio.iter().any(|a| a == "flac");
    }
    // HDR: a codec profile that lists HDR10/DOVI among the allowed range types.
    let text = profile.get("CodecProfiles").map(|v| v.to_string()).unwrap_or_default();
    c.hdr = text.contains("HDR10") || text.contains("DOVI");
    if let Some(b) = profile.get("MaxStreamingBitrate").and_then(Value::as_u64) {
        c.max_bitrate = b;
    }
    c
}

/// Relative audio index for a global stream index.
async fn audio_rel(state: &AppState, file_id: i64, global: Option<i64>) -> Option<usize> {
    let g = global?;
    let raw: Value = sqlx::query_scalar::<_, Option<String>>("SELECT probe FROM media_files WHERE id = ?").bind(file_id).fetch_one(&state.db).await.ok()?.and_then(|j| serde_json::from_str(&j).ok())?;
    raw.get("streams")?.as_array()?.iter().filter(|s| sv(s, "codec_type") == "audio").position(|s| s.get("index").and_then(Value::as_i64) == Some(g))
}

/// Text subtitles get a URL the app loads alongside the video.
fn add_delivery(ms: &mut Value, item_id: &str, token: &str) {
    let msid = ms["Id"].as_str().unwrap_or_default().to_owned();
    if let Some(streams) = ms.get_mut("MediaStreams").and_then(Value::as_array_mut) {
        for s in streams.iter_mut().filter(|s| s["Type"] == "Subtitle") {
            if s["IsTextSubtitleStream"] == true {
                let idx = s["Index"].as_i64().unwrap_or(0);
                s["DeliveryMethod"] = json!("External");
                s["DeliveryUrl"] = json!(format!("/Videos/{item_id}/{msid}/Subtitles/{idx}/0/Stream.vtt?api_key={token}"));
                s["IsExternalUrl"] = json!(false);
            } else {
                s["DeliveryMethod"] = json!("Embed");
            }
        }
    }
}

async fn playback_info(state: AppState, jf: Jf, id: String, p: Params, body: Value) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let msid = body.get("MediaSourceId").and_then(Value::as_str).map(str::to_owned).or(p.get("mediasourceid").map(str::to_owned));
    let (file_id, _, _, _) = file_for(&state, &id, msid.as_deref()).await?;
    let mut ms = media_source(&state, file_id, &id).await?;
    let caps = caps_of(body.get("DeviceProfile"));
    let start = body.get("StartTimeTicks").and_then(Value::as_i64).or(p.num("starttimeticks")).unwrap_or(0) as f64 / 10_000_000.0;
    let audio_global = body.get("AudioStreamIndex").and_then(Value::as_i64).or(p.num("audiostreamindex"));
    let audio = audio_rel(&state, file_id, audio_global).await;
    let allow_direct = body.get("EnableDirectPlay").and_then(Value::as_bool).unwrap_or(true);
    let token = jf.client.token.clone().unwrap_or_default();
    // Matinee's own decision: direct, repackage, or convert.
    let req = PlayRequest { file_id: Some(file_id), start: Some(start), caps: caps.clone(), audio, force_transcode: !allow_direct && false, ..Default::default() };
    let info = crate::stream::start(state.clone(), jf.user.clone(), req).await?;
    let direct = info.method == "direct" && allow_direct;
    ms["SupportsDirectPlay"] = json!(direct);
    ms["SupportsDirectStream"] = json!(direct);
    if !direct {
        ms["TranscodingUrl"] = json!(format!("/videos/{id}/master.m3u8?MediaSourceId={}&PlaySessionId={}&api_key={token}", ms["Id"].as_str().unwrap_or(""), info.session));
        ms["TranscodingSubProtocol"] = json!("hls");
        ms["TranscodingContainer"] = json!("mp4");
        ms["TranscodeReasons"] = json!([info.reason]);
    }
    add_delivery(&mut ms, &id, &token);
    Ok(Json(json!({ "MediaSources": [ms], "PlaySessionId": info.session })))
}

async fn playback_info_get(State(state): State<AppState>, jf: Jf, Path(id): Path<String>, p: Params) -> AppResult<Json<Value>> {
    playback_info(state, jf, id, p, Value::Null).await
}

async fn playback_info_post(State(state): State<AppState>, jf: Jf, Path(id): Path<String>, p: Params, body: axum::body::Bytes) -> AppResult<Json<Value>> {
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    playback_info(state, jf, id, p, body).await
}

/// The file itself (direct play), with byte ranges.
async fn stream_file(State(state): State<AppState>, jf: Jf, Path(id): Path<String>, p: Params, req: Request) -> AppResult<Response> {
    grown_up(&jf)?;
    let (_, path, _, _) = file_for(&state, &id, p.get("mediasourceid")).await?;
    let res = tower_http::services::ServeFile::new(path).oneshot(req).await.map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(res.map(axum::body::Body::new).into_response())
}

async fn stream_file_ext(State(state): State<AppState>, jf: Jf, Path((id, _ext)): Path<(String, String)>, p: Params, req: Request) -> AppResult<Response> {
    stream_file(State(state), jf, Path(id), p, req).await
}

/// The HLS master playlist: points at the session's playlist (starting a
/// conversion when the app asks without one, e.g. after a seek).
async fn master(State(state): State<AppState>, jf: Jf, Path(id): Path<String>, p: Params) -> AppResult<Response> {
    grown_up(&jf)?;
    let session = match p.get("playsessionid").and_then(|s| state.sessions.get(s)) {
        Some(s) if p.num("starttimeticks").unwrap_or(0) == 0 => s.id.clone(),
        _ => {
            let (file_id, _, _, _) = file_for(&state, &id, p.get("mediasourceid")).await?;
            let audio = audio_rel(&state, file_id, p.num("audiostreamindex")).await;
            let start = p.num("starttimeticks").unwrap_or(0) as f64 / 10_000_000.0;
            // Asked for HLS: it can't take the file as is; aim for H.264/AAC.
            let caps = ClientCaps { h264: true, aac: true, max_height: 2160, ..Default::default() };
            let req = PlayRequest { file_id: Some(file_id), start: Some(start), caps, audio, force_transcode: true, ..Default::default() };
            crate::stream::start(state.clone(), jf.user.clone(), req).await?.session
        }
    };
    let body = format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-STREAM-INF:BANDWIDTH=20000000\nhls/{session}/index.m3u8\n");
    Ok(([(header::CONTENT_TYPE, "application/vnd.apple.mpegurl"), (header::CACHE_CONTROL, "no-cache")], body).into_response())
}

async fn hls(State(state): State<AppState>, Path((_id, session, name)): Path<(String, String, String)>) -> AppResult<Response> {
    let s = state.sessions.get(&session).ok_or(AppError::NotFound)?;
    crate::stream::hls_file_of(&s, &name).await
}

/// A text subtitle as WebVTT (or SRT), by its stream index in the file.
async fn subtitle_impl(state: &AppState, jf: &Jf, id: &str, msid: &str, index: i64, fmt: &str) -> AppResult<Response> {
    grown_up(jf)?;
    let (file_id, path, _, _) = file_for(state, id, Some(msid)).await?;
    let raw: Value = sqlx::query_scalar::<_, Option<String>>("SELECT probe FROM media_files WHERE id = ?").bind(file_id).fetch_one(&state.db).await?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    let n = raw.get("streams").and_then(Value::as_array).and_then(|a| a.iter().filter(|s| sv(s, "codec_type") == "subtitle").position(|s| s.get("index").and_then(Value::as_i64) == Some(index))).ok_or(AppError::NotFound)?;
    let cache = state.config.data_dir.join("subtitles").join(format!("{file_id}-{n}.vtt"));
    let res = crate::stream::vtt_response(&path, n, &cache, 0.0).await?;
    if fmt.eq_ignore_ascii_case("srt") {
        let vtt = tokio::fs::read_to_string(&cache).await?;
        return Ok(([(header::CONTENT_TYPE, "application/x-subrip; charset=utf-8")], vtt_to_srt(&vtt)).into_response());
    }
    Ok(res)
}

pub fn vtt_to_srt(vtt: &str) -> String {
    let mut out = String::new();
    let mut n = 0;
    for block in vtt.replace("\r\n", "\n").split("\n\n") {
        let Some(line) = block.lines().find(|l| l.contains("-->")) else { continue };
        n += 1;
        let text: Vec<&str> = block.lines().skip_while(|l| !l.contains("-->")).skip(1).collect();
        let fix = |t: &str| {
            let t = t.trim();
            let t = if t.matches(':').count() == 1 { format!("00:{t}") } else { t.to_owned() };
            t.replace('.', ",")
        };
        let (a, b) = line.split_once("-->").unwrap_or((line, line));
        let b = b.split_whitespace().next().unwrap_or("");
        out.push_str(&format!("{n}\n{} --> {}\n{}\n\n", fix(a), fix(b), text.join("\n")));
    }
    out
}

async fn subtitle(State(state): State<AppState>, jf: Jf, Path((id, msid, index, fmt)): Path<(String, String, i64, String)>) -> AppResult<Response> {
    subtitle_impl(&state, &jf, &id, &msid, index, &fmt).await
}

async fn subtitle_at(State(state): State<AppState>, jf: Jf, Path((id, msid, index, _ticks, fmt)): Path<(String, String, i64, String, String)>) -> AppResult<Response> {
    subtitle_impl(&state, &jf, &id, &msid, index, &fmt).await
}

async fn stop_encoding(State(state): State<AppState>, _jf: Jf, p: Params) -> StatusCode {
    if let Some(s) = p.get("playsessionid") {
        state.sessions.stop(s);
    }
    StatusCode::NO_CONTENT
}

/// Start / progress reports: keep the session alive, save the position.
async fn playing(State(state): State<AppState>, jf: Jf, Json(body): Json<Value>) -> AppResult<StatusCode> {
    report(&state, &jf, &body, false).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn stopped(State(state): State<AppState>, jf: Jf, Json(body): Json<Value>) -> AppResult<StatusCode> {
    report(&state, &jf, &body, true).await?;
    if let Some(s) = body.get("PlaySessionId").and_then(Value::as_str) {
        state.sessions.stop(s);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn report(state: &AppState, jf: &Jf, body: &Value, stop: bool) -> AppResult<()> {
    grown_up(jf)?;
    if let Some(s) = body.get("PlaySessionId").and_then(Value::as_str).and_then(|s| state.sessions.get(s)) {
        s.touch();
    }
    let Some(item) = body.get("ItemId").and_then(Value::as_str).and_then(Jid::parse) else { return Ok(()) };
    let (title, episode) = match item {
        Jid::Title(t) => (Some(t), None),
        Jid::Episode(e) => (None, Some(e)),
        _ => return Ok(()),
    };
    let position = body.get("PositionTicks").and_then(Value::as_i64).unwrap_or(0) as f64 / 10_000_000.0;
    if position <= 0.0 && !stop {
        return Ok(());
    }
    let msid = body.get("MediaSourceId").and_then(Value::as_str);
    let id = item.enc();
    let duration = match file_for(state, &id, msid).await {
        Ok((f, path, _, _)) => crate::stream::probe(state, f, &path).await.map(|p| p.duration).unwrap_or(0.0),
        Err(_) => 0.0,
    };
    let ended = stop && body.get("Failed").and_then(Value::as_bool) != Some(true) && duration > 0.0 && position >= duration - 5.0;
    crate::stream::save_progress(state, jf.user.id, title, episode, position, duration, ended).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn vtt_srt() {
        let s = super::vtt_to_srt("WEBVTT\n\n00:01.500 --> 00:03.000 line:90%\nHello\n\n01:00:00.000 --> 01:00:02.000\nBye\n");
        assert_eq!(s, "1\n00:00:01,500 --> 00:00:03,000\nHello\n\n2\n01:00:00,000 --> 01:00:02,000\nBye\n\n");
    }

    #[test]
    fn device_profiles() {
        let web = serde_json::json!({ "DirectPlayProfiles": [ { "Container": "mp4,m4v", "Type": "Video", "VideoCodec": "h264,vp9", "AudioCodec": "aac,mp3,opus" } ] });
        let c = super::caps_of(Some(&web));
        assert!(c.h264 && c.vp9 && !c.hevc && !c.mkv && c.aac && !c.ac3);
        let all = super::caps_of(None);
        assert!(all.hevc && all.mkv && all.hdr);
    }
}
