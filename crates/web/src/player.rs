//! The video player: full-screen overlay with its own controls, audio and
//! subtitle choice, auto crop, resume and Up next.

use crate::api::ApiError;
use crate::ctx;
use crate::library::img;
use gloo_net::http::Request;
use leptos::prelude::*;
use leptos::task::spawn_local;
use matinee_core::*;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/player.js")]
extern "C" {
    #[wasm_bindgen(js_name = clientCaps)]
    fn client_caps() -> String;
    #[wasm_bindgen(catch)]
    async fn attach(video: &web_sys::HtmlVideoElement, url: &str, hls: bool, start_at: f64) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = noteCodecFailure)]
    fn note_codec_failure();
    #[wasm_bindgen(js_name = isCodecError)]
    fn is_codec_error(msg: &str) -> bool;
    fn detach(video: &web_sys::HtmlVideoElement);
    #[wasm_bindgen(js_name = seekableEnd)]
    fn seekable_end(video: &web_sys::HtmlVideoElement) -> f64;
    #[wasm_bindgen(js_name = bufferedEnd)]
    fn buffered_end(video: &web_sys::HtmlVideoElement) -> f64;
    #[wasm_bindgen(js_name = detectCrop)]
    async fn detect_crop(video: &web_sys::HtmlVideoElement) -> JsValue;
    #[wasm_bindgen(js_name = applyCrop)]
    fn apply_crop(video: &web_sys::HtmlVideoElement, crop: &str);
    #[wasm_bindgen(js_name = toggleFullscreen)]
    fn toggle_fullscreen(el: &web_sys::Element);
    #[wasm_bindgen(js_name = showTextTrack)]
    fn show_text_track(video: &web_sys::HtmlVideoElement, id: &str);
    #[wasm_bindgen(js_name = shiftTextTrack)]
    fn shift_text_track(video: &web_sys::HtmlVideoElement, id: &str, seconds: f64);
    #[wasm_bindgen(js_name = playError)]
    fn play_error(video: &web_sys::HtmlVideoElement) -> String;
    #[wasm_bindgen(js_name = togglePip)]
    fn toggle_pip(video: &web_sys::HtmlVideoElement);
}

/// What to play.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Target {
    pub file_id: Option<i64>,
    pub episode_id: Option<i64>,
    pub title_id: Option<i64>,
    /// Seconds; None resumes.
    pub start: Option<f64>,
    /// A release to stream (Premiumize) instead of a file on the drive.
    pub source: Option<SourceRef>,
    /// Play privately: nothing about it goes into the history.
    pub private: bool,
}

/// The answer to POST /api/play: a stream, or Premiumize still fetching it.
enum PlayReply {
    Ready(PlayInfo),
    /// (release name, 0..1)
    Fetching(String, f64),
}

async fn request_play(req: &PlayRequest) -> Result<PlayReply, ApiError> {
    let r = Request::post("/api/play").json(req).map_err(|e| ApiError::Message(e.to_string()))?.send().await.map_err(|e| ApiError::Message(e.to_string()))?;
    match r.status() {
        401 => Err(ApiError::Unauthorized),
        202 => {
            let v: serde_json::Value = r.json().await.map_err(|e| ApiError::Message(e.to_string()))?;
            Ok(PlayReply::Fetching(v["name"].as_str().unwrap_or_default().to_owned(), v["progress"].as_f64().unwrap_or(0.0)))
        }
        200..=299 => r.json().await.map(PlayReply::Ready).map_err(|e| ApiError::Message(e.to_string())),
        _ => Err(ApiError::Message(r.text().await.unwrap_or_default())),
    }
}

pub(crate) async fn sleep_ms(ms: i32) {
    let p = js_sys::Promise::new(&mut |done, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

async fn post_empty<B: serde::Serialize>(url: &str, body: &B) {
    if let Ok(req) = Request::post(url).json(body) {
        let _ = req.send().await;
    }
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as i64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn track_name(t: &MediaTrack) -> String {
    let mut parts = Vec::new();
    if !t.language.is_empty() && t.language != "und" {
        parts.push(t.language.to_uppercase());
    }
    if !t.title.is_empty() {
        parts.push(t.title.clone());
    }
    parts.push(t.codec.to_uppercase());
    if let Some(c) = t.channels {
        parts.push(match c { 1 => "mono".into(), 2 => "stereo".into(), 6 => "5.1".into(), 8 => "7.1".into(), n => format!("{n} ch") });
    }
    if t.forced {
        parts.push("forced".into());
    }
    parts.join(" · ")
}

/// Material-style 24px icon paths for the controls.
fn icon(name: &'static str) -> impl IntoView {
    let d = match name {
        "play" => "M8 5v14l11-7z",
        "pause" => "M6 19h4V5H6v14zm8-14v14h4V5h-4z",
        "prev" => "M6 6h2v12H6zm3.5 6 8.5 6V6z",
        "next" => "M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z",
        "back" => "M12 5V1L7 6l5 5V7c3.31 0 6 2.69 6 6s-2.69 6-6 6-6-2.69-6-6H4c0 4.42 3.58 8 8 8s8-3.58 8-8-3.58-8-8-8z",
        "fwd" => "M12 5V1l5 5-5 5V7c-3.31 0-6 2.69-6 6s2.69 6 6 6 6-2.69 6-6h2c0 4.42-3.58 8-8 8s-8-3.58-8-8 3.58-8 8-8z",
        "volume" => "M3 9v6h4l5 5V4L7 9H3zm13.5 3A4.5 4.5 0 0 0 14 7.97v8.05c1.48-.73 2.5-2.25 2.5-4.02zM14 3.23v2.06c2.89.86 5 3.54 5 6.71s-2.11 5.85-5 6.71v2.06c4.01-.91 7-4.49 7-8.77s-2.99-7.86-7-8.77z",
        "mute" => "M16.5 12A4.5 4.5 0 0 0 14 7.97v2.21l2.45 2.45c.03-.2.05-.41.05-.63zm2.5 0c0 .94-.2 1.82-.54 2.64l1.51 1.51A8.8 8.8 0 0 0 21 12c0-4.28-2.99-7.86-7-8.77v2.06c2.89.86 5 3.54 5 6.71zM4.27 3 3 4.27 7.73 9H3v6h4l5 5v-6.73l4.25 4.25c-.67.52-1.42.93-2.25 1.18v2.06a8.99 8.99 0 0 0 3.69-1.81L19.73 21 21 19.73l-9-9L4.27 3zM12 4 9.91 6.09 12 8.18V4z",
        "cc" => "M19 4H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h14c1.1 0 2-.9 2-2V6a2 2 0 0 0-2-2zm-8 7H9.5v-.5h-2v3h2V13H11v1c0 .55-.45 1-1 1H7c-.55 0-1-.45-1-1v-4c0-.55.45-1 1-1h3c.55 0 1 .45 1 1v1zm7 0h-1.5v-.5h-2v3h2V13H18v1c0 .55-.45 1-1 1h-3c-.55 0-1-.45-1-1v-4c0-.55.45-1 1-1h3c.55 0 1 .45 1 1v1z",
        "audio" => "M12 3v10.55A4 4 0 1 0 14 17V7h4V3h-6z",
        "crop" => "M17 15h2V7a2 2 0 0 0-2-2H9v2h8v8zM7 17V1H5v4H1v2h4v10a2 2 0 0 0 2 2h10v4h2v-4h4v-2H7z",
        "pip" => "M19 7h-8v6h8V7zm2-4H3a2 2 0 0 0-2 2v14c0 1.1.9 1.98 2 1.98h18c1.1 0 2-.88 2-1.98V5a2 2 0 0 0-2-2zm0 16.01H3V4.98h18v14.03z",
        "full" => "M7 14H5v5h5v-2H7v-3zm-2-4h2V7h3V5H5v5zm12 7h-3v2h5v-5h-2v3zM14 5v2h3v3h2V5h-5z",
        _ => "M15.41 7.41 14 6l-6 6 6 6 1.41-1.41L10.83 12z", // back arrow
    };
    view! { <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d=d/></svg> }
}

#[component]
pub fn Player(target: Target) -> impl IntoView {
    let ctx = ctx();
    let video = NodeRef::<leptos::html::Video>::new();
    let stage = NodeRef::<leptos::html::Div>::new();
    let info = RwSignal::new(None::<PlayInfo>);
    let error = RwSignal::new(None::<String>);
    let loading = RwSignal::new(true);
    // Already asked again for a converted stream after a codec error.
    let codec_retry = StoredValue::new(false);
    // Premiumize fetching the release for this stream: (name, 0..1).
    let fetching = RwSignal::new(None::<(String, f64)>);
    // Position in the whole video = stream offset + video.currentTime.
    let offset = RwSignal::new(0.0f64);
    let now = RwSignal::new(0.0f64);
    let buffered = RwSignal::new(0.0f64);
    let paused = RwSignal::new(true);
    let muted = RwSignal::new(false);
    let volume = RwSignal::new(1.0f64);
    let controls = RwSignal::new(true);
    let menu = RwSignal::new(None::<&'static str>);
    let subtitle = RwSignal::new(None::<usize>);
    // Subtitle size, kept in this browser for every video (10% to 250%).
    let storage = || web_sys::window().and_then(|w| w.local_storage().ok().flatten());
    let sub_scale = RwSignal::new(storage().and_then(|s| s.get_item("matinee.sub_scale").ok().flatten()).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0));
    let set_scale = move |v: f64| {
        let v = (v.clamp(0.1, 2.5) * 100.0).round() / 100.0;
        sub_scale.set(v);
        if let Some(s) = storage() { let _ = s.set_item("matinee.sub_scale", &v.to_string()); }
    };
    let step = move |up: bool| { let c = sub_scale.get_untracked(); set_scale(c + if up { if c >= 0.5 { 0.1 } else { 0.05 } } else if c > 0.5 { -0.1 } else { -0.05 }); };
    // Whether the current stream has a subtitle burned into the picture.
    let burned = RwSignal::new(false);
    let crop = RwSignal::new(String::new());
    let up_next = RwSignal::new(None::<i64>);
    let hide_at = StoredValue::new(0.0f64);
    // Touch input: the last pointer was a finger; last tap (time, x fraction); the skip ripple.
    let touch = StoredValue::new(false);
    let last_tap = StoredValue::new((0.0f64, 0.5f64));
    let skip_flash = RwSignal::new(None::<(&'static str, f64)>);
    let alive = StoredValue::new(true);
    let current = StoredValue::new(target.clone());
    // Each stream request gets a number; replies to older ones are dropped.
    let seq = StoredValue::new(0u32);
    // While a new stream starts after a far seek, the clock shows where it's going.
    let hold = StoredValue::new(None::<f64>);
    // Automatic restarts after a stream error (reset once playback runs again).
    let recoveries = StoredValue::new(0u32);
    // A torrent starting up: peers, speed, progress (from qBittorrent).
    let torrent = RwSignal::new(None::<serde_json::Value>);
    // Subtitles from online sites for what's playing (searched once per title/episode/release).
    let online = RwSignal::new(Vec::<MediaTrack>::new());
    let online_for = StoredValue::new(String::new());

    // The last position sent: reports that wouldn't change it are skipped (a
    // paused tab left open elsewhere mustn't overwrite newer progress).
    let reported = StoredValue::new(-1.0f64);
    let close = move || {
        alive.set_value(false);
        if let Some(v) = video.get_untracked() {
            detach(&v);
        }
        if let Some(i) = info.get_untracked() {
            let session = i.session.clone();
            // The last resume point goes with the stop, so it can't arrive
            // after the stream is gone.
            let pos = now.get_untracked();
            let at = if loading.get_untracked() || (pos - reported.get_value()).abs() < 1.0 { String::new() } else { format!("?file_id={}&position={pos}&duration={}", i.file_id, i.duration) };
            spawn_local(async move {
                if let Ok(r) = Request::delete(&format!("/api/play/{session}{at}")).build() {
                    let _ = r.send().await;
                }
            });
        }
        if let Some(d) = web_sys::window().and_then(|w| w.document())
            && d.fullscreen_element().is_some()
        {
            d.exit_fullscreen();
        }
        ctx.player.set(None);
    };

    let report = move |ended: bool| {
        let Some(i) = info.get_untracked() else { return };
        let position = now.get_untracked();
        if !ended && (loading.get_untracked() || (position - reported.get_value()).abs() < 1.0) {
            return;
        }
        reported.set_value(position);
        let body = ProgressReport { file_id: i.file_id, position, duration: i.duration, ended, session: Some(i.session.clone()) };
        spawn_local(async move { post_empty("/api/progress", &body).await });
    };
    // Leaving the page or hiding it (phone locked, app switched): send where
    // we are with a beacon, which the browser delivers even as the page goes.
    let beacon = move || {
        let Some(i) = info.get_untracked() else { return };
        let position = now.get_untracked();
        if loading.get_untracked() || (position - reported.get_value()).abs() < 1.0 {
            return;
        }
        let body = ProgressReport { file_id: i.file_id, position, duration: i.duration, ended: false, session: Some(i.session.clone()) };
        let Ok(text) = serde_json::to_string(&body) else { return };
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type("application/json");
        let parts = js_sys::Array::of1(&text.into());
        if let (Some(w), Ok(blob)) = (web_sys::window(), web_sys::Blob::new_with_str_sequence_and_options(&parts, &opts))
            && w.navigator().send_beacon_with_opt_blob("/api/progress", Some(&blob)).unwrap_or(false)
        {
            reported.set_value(position);
        }
    };
    let hide = window_event_listener(leptos::ev::pagehide, move |_| beacon());
    // visibilitychange is fired at the document and bubbles to the window.
    let vis = window_event_listener_untyped("visibilitychange", move |_| {
        if web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.visibility_state() == web_sys::VisibilityState::Hidden) {
            beacon();
        }
    });
    on_cleanup(move || {
        hide.remove();
        vis.remove();
    });

    // Ask the server for a stream (first time, or after audio/subtitle/far seek).
    let load = move |t: Target, audio: Option<usize>, burn: Option<usize>, start: Option<f64>| {
        loading.set(true);
        error.set(None);
        burned.set(burn.is_some());
        let caps: ClientCaps = serde_json::from_str(&client_caps()).unwrap_or_default();
        let req = PlayRequest {
            file_id: t.file_id,
            episode_id: t.episode_id,
            title_id: t.title_id,
            start: start.or(t.start),
            caps,
            audio,
            burn_subtitle: burn,
            crop: false,
            force_transcode: false,
            source: t.source.clone(),
            private: t.private,
            vod_hls: false,
            debrid_only: false,
        };
        seq.update_value(|n| *n += 1);
        let mine = seq.get_value();
        let stop = |s: String| spawn_local(async move {
            if let Ok(r) = Request::delete(&format!("/api/play/{s}")).build() {
                let _ = r.send().await;
            }
        });
        spawn_local(async move {
            // A release Premiumize doesn't have yet: it fetches it into the
            // cloud (nothing goes on the drive); ask again until it's there.
            let reply = loop {
                match request_play(&req).await {
                    Ok(PlayReply::Fetching(name, progress)) => {
                        if mine != seq.get_value() || !alive.get_value() {
                            return;
                        }
                        fetching.set(Some((name, progress)));
                        sleep_ms(4000).await;
                        if mine != seq.get_value() || !alive.get_value() {
                            return;
                        }
                    }
                    Ok(PlayReply::Ready(p)) => break Ok(p),
                    Err(e) => break Err(e),
                }
            };
            fetching.set(None);
            match reply {
                Ok(p) if mine != seq.get_value() || !alive.get_value() => stop(p.session),
                Ok(p) => {
                    if let Some(s) = info.get_untracked().map(|i| i.session).filter(|s| *s != p.session) {
                        stop(s);
                    }
                    let Some(v) = video.get_untracked() else { return };
                    // Direct play starts at the resume point inside the file; HLS streams start there.
                    let resume = req.start.unwrap_or(0.0);
                    let direct_start = if p.hls { 0.0 } else { resume.max(p.start) };
                    offset.set(p.start);
                    if p.auto_crop {
                        crop.set("auto".into());
                    }
                    let (url, hls) = (p.url.clone(), p.hls);
                    info.set(Some(p));
                    if let Err(e) = attach(&v, &url, hls, direct_start).await {
                        error.set(Some(e.as_string().unwrap_or_else(|| "Couldn't start the video.".into())));
                    }
                    hold.set_value(None);
                    // Online subtitles: once per thing being played (seeks keep them).
                    let key = format!("{:?}|{:?}|{:?}", t.episode_id, t.title_id, t.source.as_ref().map(|s| s.title.clone()));
                    if online_for.get_value() != key {
                        online_for.set_value(key);
                        online.set(Vec::new());
                        // Start with the person's subtitles (picture ones would need the
                        // video converted: those wait for a pick from the menu).
                        let (pick, want) = info.get_untracked().map(|i| {
                            let text = i.subtitle_pick.filter(|p| i.subtitles.iter().any(|s| s.index == *p && !s.image));
                            (text, if text.is_some() { String::new() } else { i.subtitle_language.clone() })
                        }).unwrap_or_default();
                        if !burned.get_untracked() {
                            subtitle.set(pick);
                        }
                        let q = match info.get_untracked() {
                            Some(i) if i.method == "direct" && t.source.is_none() => format!("file_id={}", i.file_id),
                            Some(i) => format!("session={}", i.session),
                            None => String::new(),
                        };
                        spawn_local(async move {
                            if let Ok(r) = Request::get(&format!("/api/subtitles/search?{q}")).send().await {
                                if r.ok() {
                                    if let Ok(list) = r.json::<Vec<MediaTrack>>().await {
                                        // Nothing in the person's language in the file: the best
                                        // one found online (the list comes best first).
                                        let best = (!want.is_empty() && subtitle.get_untracked().is_none())
                                            .then(|| list.iter().find(|s| s.language == want).map(|s| s.index))
                                            .flatten();
                                        online.set(list);
                                        if let Some(b) = best.filter(|_| alive.get_value()) {
                                            subtitle.set(Some(b));
                                            // Once its <track> is on the page.
                                            set_timeout(move || if let Some(v) = video.get_untracked() { show_text_track(&v, &format!("sub-{b}")) }, std::time::Duration::from_millis(100));
                                        }
                                    }
                                }
                            }
                        });
                    }
                    // The subtitle <track>s were rebuilt for this stream: show the chosen one again.
                    if !burned.get_untracked() {
                        show_text_track(&v, &subtitle.get_untracked().map(|c| format!("sub-{c}")).unwrap_or_default());
                    }
                    let _ = v.play();
                }
                Err(_) if mine != seq.get_value() => return,
                Err(ApiError::Unauthorized) => ctx.fail(ApiError::Unauthorized),
                Err(ApiError::Message(m)) => error.set(Some(m)),
            }
            loading.set(false);
        });
    };
    load(target.clone(), None, None, None);

    // Clock: position, buffering, progress reports every 10 s, controls auto-hide.
    let tick = set_interval_with_handle(
        move || {
            let Some(v) = video.get_untracked() else { return };
            now.set(hold.get_value().unwrap_or_else(|| offset.get_untracked() + v.current_time()));
            buffered.set(offset.get_untracked() + buffered_end(&v));
            paused.set(v.paused());
            let t = js_sys::Date::now();
            if v.paused() && !controls.get_untracked() {
                controls.set(true);
            }
            if controls.get_untracked() && !v.paused() && menu.get_untracked().is_none() && t > hide_at.get_value() {
                controls.set(false);
            }
        },
        std::time::Duration::from_millis(250),
    )
    .ok();
    let torrent_poll = set_interval_with_handle(
        move || {
            let hash = current.get_value().source.and_then(|s| s.infohash);
            let Some(hash) = hash.filter(|_| loading.get_untracked() && alive.get_value()) else {
                if torrent.get_untracked().is_some() && !loading.get_untracked() {
                    torrent.set(None);
                }
                return;
            };
            spawn_local(async move {
                if let Ok(r) = Request::get(&format!("/api/stream/torrent/{hash}/status")).send().await {
                    if let Ok(v) = r.json::<serde_json::Value>().await {
                        torrent.set(v.get("found").and_then(|f| f.as_bool()).unwrap_or(false).then_some(v));
                    }
                }
            });
        },
        std::time::Duration::from_millis(1000),
    )
    .ok();
    let reporter = set_interval_with_handle(move || if !paused.get_untracked() { report(false) }, std::time::Duration::from_secs(10)).ok();
    on_cleanup(move || {
        if let Some(t) = tick {
            t.clear();
        }
        if let Some(r) = reporter {
            r.clear();
        }
        if let Some(t) = torrent_poll {
            t.clear();
        }
    });

    let poke = move || {
        controls.set(true);
        hide_at.set_value(js_sys::Date::now() + 3000.0);
    };

    let play_pause = move || {
        if let Some(v) = video.get_untracked() {
            if v.paused() {
                let _ = v.play();
            } else {
                let _ = v.pause();
                report(false);
            }
        }
        poke();
    };

    // Seek to `t` seconds into the video; past what this stream has, start a new one there.
    let seek = move |t: f64| {
        let Some(i) = info.get_untracked() else { return };
        let t = t.clamp(0.0, (i.duration - 1.0).max(0.0));
        let Some(v) = video.get_untracked() else { return };
        let local = t - offset.get_untracked();
        if !i.hls || (local >= 0.0 && local <= seekable_end(&v) + 1.0) {
            v.set_current_time(local.max(0.0));
        } else {
            // Coalesce a burst of seeks (holding an arrow key) into one new stream.
            hold.set_value(Some(t));
            loading.set(true);
            let _ = v.pause();
            set_timeout(
                move || {
                    if hold.get_value() != Some(t) || !alive.get_value() {
                        return;
                    }
                    let audio = Some(i.audio_selected);
                    let burn = subtitle.get_untracked().filter(|s| i.subtitles.iter().any(|x| x.index == *s && x.image));
                    load(current.get_value(), audio, burn, Some(t));
                },
                std::time::Duration::from_millis(400),
            );
        }
        now.set(t);
        poke();
    };

    // Text subtitles are <track> elements; image ones are burned in by a new stream.
    // Subtitle timing (ms) applied in this player since the track was picked.
    let sub_delay = RwSignal::new(0i64);
    let nudge = move |ms: i64| {
        let (Some(v), Some(c)) = (video.get_untracked(), subtitle.get_untracked()) else { return };
        shift_text_track(&v, &format!("sub-{c}"), ms as f64 / 1000.0);
        sub_delay.update(|d| *d += ms);
    };
    // A saved subtitle file: its id, so the timing can be written into it.
    let saved_sub = move || -> Option<i64> {
        let c = subtitle.get()?;
        let i = info.get()?;
        let url = i.subtitles.iter().find(|s| s.index == c)?.url.clone()?;
        url.strip_prefix("/api/subtitles/saved/")?.split('/').next()?.parse().ok()
    };
    let save_timing = move |_| {
        let (Some(id), ms) = (saved_sub(), sub_delay.get_untracked()) else { return };
        spawn_local(async move {
            match crate::api::subtitle_shift(id, ms).await {
                Ok(_) => {
                    sub_delay.set(0);
                    ctx.say("Saved the new timing into the subtitle file.", true);
                }
                Err(e) => ctx.fail(e),
            }
        });
    };
    let set_subtitle = move |choice: Option<usize>| {
        sub_delay.set(0);
        subtitle.set(choice);
        menu.set(None);
        let Some(i) = info.get_untracked() else { return };
        let image = choice.and_then(|c| i.subtitles.iter().find(|s| s.index == c)).is_some_and(|s| s.image);
        if image || burned.get_untracked() {
            load(current.get_value(), Some(i.audio_selected), choice, Some(now.get_untracked()));
            return;
        }
        if let Some(v) = video.get_untracked() {
            show_text_track(&v, &choice.map(|c| format!("sub-{c}")).unwrap_or_default());
        }
    };

    let set_audio = move |a: usize| {
        menu.set(None);
        if info.get_untracked().is_some_and(|i| i.audio_selected == a) {
            return;
        }
        load(current.get_value(), Some(a), None, Some(now.get_untracked()));
    };

    let run_crop = move |remember: Option<bool>| {
        let Some(v) = video.get_untracked() else { return };
        spawn_local(async move {
            let found = detect_crop(&v).await.as_string().unwrap_or_default();
            if found.is_empty() {
                ctx.say("No black bars to crop here.", true);
            }
            apply_crop(&v, &found);
            crop.set(found);
        });
        if let (Some(on), Some(t)) = (remember, info.get_untracked().and_then(|i| i.title_id)) {
            spawn_local(async move { post_empty(&format!("/api/titles/{t}/autocrop"), &serde_json::json!({ "on": on })).await });
        }
    };
    let clear_crop = move || {
        if let Some(v) = video.get_untracked() {
            apply_crop(&v, "");
        }
        crop.set(String::new());
    };
    // Keep the crop right when the window or picture size changes.
    let _resize = window_event_listener(leptos::ev::resize, move |_| {
        if let Some(v) = video.get_untracked() {
            let c = crop.get_untracked();
            if !c.is_empty() && c != "auto" {
                apply_crop(&v, &c);
            }
        }
    });

    let go_episode = move |ep: i64| {
        report(false);
        reported.set_value(-1.0);
        up_next.set(None);
        // Streaming a pack: its neighbouring episodes play from the same release.
        let source = info.get_untracked().and_then(|i| if i.next_episode == Some(ep) { i.next_source } else if i.previous_episode == Some(ep) { i.previous_source } else { None });
        let private = current.get_value().private;
        let t = Target { episode_id: Some(ep), source, private, ..Default::default() };
        current.set_value(t.clone());
        subtitle.set(None);
        load(t, None, None, Some(0.0));
    };

    let on_ended = move |_| {
        report(true);
        if let Some(next) = info.get_untracked().and_then(|i| i.next_episode) {
            up_next.set(Some(next));
            spawn_local(async move {
                crate::torrents::store::sleep(10_000).await;
                if alive.get_value() && up_next.get_untracked() == Some(next) {
                    go_episode(next);
                }
            });
        }
    };

    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        let k = ev.key();
        match k.as_str() {
            " " | "k" => { ev.prevent_default(); play_pause(); }
            "f" => if let Some(s) = stage.get_untracked() { toggle_fullscreen(&s); },
            "m" => if let Some(v) = video.get_untracked() { v.set_muted(!v.muted()); muted.set(v.muted()); },
            "ArrowLeft" => { ev.prevent_default(); seek(now.get_untracked() - if ev.shift_key() { 60.0 } else { 10.0 }); }
            "ArrowRight" => { ev.prevent_default(); seek(now.get_untracked() + if ev.shift_key() { 60.0 } else { 10.0 }); }
            "ArrowUp" => { ev.prevent_default(); if let Some(v) = video.get_untracked() { let n = (v.volume() + 0.1).min(1.0); v.set_volume(n); volume.set(n); } }
            "ArrowDown" => { ev.prevent_default(); if let Some(v) = video.get_untracked() { let n = (v.volume() - 0.1).max(0.0); v.set_volume(n); volume.set(n); } }
            "n" => if let Some(n) = info.get_untracked().and_then(|i| i.next_episode) { go_episode(n); },
            "p" => if let Some(p) = info.get_untracked().and_then(|i| i.previous_episode) { go_episode(p); },
            "c" => {
                let mut subs: Vec<usize> = info.get_untracked().map(|i| i.subtitles.iter().filter(|s| !s.image).map(|s| s.index).collect()).unwrap_or_default();
                subs.extend(online.get_untracked().iter().map(|s| s.index));
                let next = match subtitle.get_untracked() { None => subs.first().copied(), Some(c) => subs.iter().skip_while(|x| **x != c).nth(1).copied() };
                set_subtitle(next);
            }
            "[" => step(false),
            "]" => step(true),
            "Escape" => if menu.get_untracked().is_some() { menu.set(None) } else { close() },
            _ => return,
        }
        poke();
    });
    on_cleanup(move || keys.remove());

    view! {
        <style>{move || format!(".player-video::cue {{ font-size: calc(clamp(16px, 2.6vw, 34px) * {}); }}", sub_scale.get())}</style>
        <div class="player" node_ref=stage class:idle=move || !controls.get() on:mousemove=move |_| poke() on:click=move |_| poke()>
            <video node_ref=video class="player-video" playsinline=true autoplay=true
                on:ended=on_ended
                on:pause=move |_| report(false)
                on:seeked=move |_| if !loading.get_untracked() { report(false) }
                on:waiting=move |_| loading.set(true)
                on:playing=move |_| { loading.set(false); recoveries.set_value(0); }
                on:canplay=move |_| loading.set(false)
                on:error=move |_| if let Some(v) = video.get_untracked() {
                    let e = play_error(&v);
                    // Detaching clears src and fires an error with nothing set: ignore that.
                    if !e.is_empty() && alive.get_value() {
                        // The browser refused the video it said it could play (HEVC copied
                        // as it is): ask again for a converted one, once, and stop claiming
                        // HEVC on this browser.
                        if is_codec_error(&e) && !codec_retry.get_value() && info.get_untracked().is_some_and(|i| i.method != "transcode") {
                            codec_retry.set_value(true);
                            note_codec_failure();
                            let i = info.get_untracked();
                            let audio = i.as_ref().map(|i| i.audio_selected);
                            load(current.get_value(), audio, None, Some(now.get_untracked()));
                            return;
                        }
                        // The stream went away (server restarted, session expired, link
                        // timed out): quietly ask for a new one where we were, twice.
                        if recoveries.get_value() < 2 {
                            recoveries.update_value(|n| *n += 1);
                            let i = info.get_untracked();
                            let audio = i.as_ref().map(|i| i.audio_selected);
                            let burn = subtitle.get_untracked().filter(|s| i.as_ref().is_some_and(|i| i.subtitles.iter().any(|x| x.index == *s && x.image)));
                            load(current.get_value(), audio, burn, Some(now.get_untracked()));
                            return;
                        }
                        loading.set(false);
                        error.set(Some(format!("Playback stopped ({e}).")));
                    }
                }
                on:loadeddata=move |_| if crop.get_untracked() == "auto" { run_crop(None) }
                on:pointerdown=move |ev: web_sys::PointerEvent| touch.set_value(ev.pointer_type() == "touch")
                on:click=move |ev| {
                    ev.stop_propagation();
                    if !touch.get_value() {
                        play_pause();
                        return;
                    }
                    // Touch: a tap shows/hides the controls; a double tap on either side skips 10 s.
                    let now_ms = js_sys::Date::now();
                    let width = stage.get_untracked().map(|s| s.client_width() as f64).unwrap_or(1.0);
                    let x = ev.client_x() as f64 / width.max(1.0);
                    let (last_t, last_x) = last_tap.get_value();
                    if now_ms - last_t < 320.0 && (x < 0.35 || x > 0.65) && (last_x < 0.35) == (x < 0.35) {
                        let step = if x < 0.35 { -10.0 } else { 10.0 };
                        seek(now.get_untracked() + step);
                        skip_flash.set(Some((if step < 0.0 { "left" } else { "right" }, js_sys::Date::now())));
                        last_tap.set_value((0.0, x));
                        return;
                    }
                    last_tap.set_value((now_ms, x));
                    if controls.get_untracked() && !paused.get_untracked() { controls.set(false) } else { poke() }
                }
                on:dblclick=move |_| if !touch.get_value() && let Some(s) = stage.get_untracked() { toggle_fullscreen(&s) }>
                {move || info.get().map(|i| i.subtitles.iter().filter(|s| !s.image).map(|s| view! {
                    <track kind="subtitles" id=format!("sub-{}", s.index) src=s.url.clone().unwrap_or_default() srclang=s.language.clone() label=track_name(s)/>
                }).collect_view())}
                {move || {
                    // Online ones are timed from the start of the video: shift them like the stream.
                    let shift = info.get().filter(|i| i.hls && i.start > 0.0).map(|i| format!("?offset={:.3}", i.start)).unwrap_or_default();
                    online.get().into_iter().map(|s| view! {
                        <track kind="subtitles" id=format!("sub-{}", s.index) src=format!("{}{shift}", s.url.clone().unwrap_or_default()) srclang=s.language.clone() label=s.title.clone()/>
                    }).collect_view()
                }}
            </video>
            {move || (loading.get() && error.get().is_none()).then(|| view! { <div class="player-spinner" aria-label="Loading"></div> })}
            {move || (loading.get() && error.get().is_none()).then(|| torrent.get()).flatten().map(|t| {
                let num = |k: &str| t.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let text = if !t.get("metadata").and_then(|v| v.as_bool()).unwrap_or(false) {
                    format!("Finding peers… {} so far", num("peers") as i64)
                } else {
                    format!("Downloading from {} peers · {:.1} MB/s · {:.0}%", num("peers") as i64, num("speed") / 1_048_576.0, num("progress") * 100.0)
                };
                view! { <div class="torrent-status">{text}</div> }
            })}
            {move || (loading.get() && error.get().is_none()).then(|| fetching.get()).flatten().map(|(name, p)| view! {
                <div class="torrent-status">{format!("Premiumize is fetching it ({:.0}%). It plays as soon as it's there; nothing is saved on the drive.", p * 100.0)}<div class="muted small ellipsis">{name}</div></div>
            })}
            {move || skip_flash.get().map(|(side, at)| {
                set_timeout(move || if skip_flash.get_untracked().is_some_and(|(_, a)| a == at) { skip_flash.set(None) }, std::time::Duration::from_millis(600));
                view! { <div class=format!("skip-flash {side}")>{if side == "left" { "−10 s" } else { "+10 s" }}</div> }
            })}
            // Big centre play button on phones when paused.
            {move || (paused.get() && !loading.get() && error.get().is_none() && ctx.mobile()).then(|| view! {
                <button class="center-play" aria-label="Play" on:click=move |ev| { ev.stop_propagation(); play_pause(); }>{icon("play")}</button>
            })}
            {move || error.get().map(|e| view! {
                <div class="player-error card"><p>{e}</p><button class="primary" on:click=move |_| close()>"Close"</button></div>
            })}
            {move || up_next.get().map(|next| view! {
                <div class="up-next card" on:click=|ev| ev.stop_propagation()>
                    <p>"Up next in 10 seconds"</p>
                    <div class="row">
                        <button class="primary" on:click=move |_| go_episode(next)>"Play now"</button>
                        <button class="ghost" on:click=move |_| up_next.set(None)>"Cancel"</button>
                    </div>
                </div>
            })}
            <div class="player-top" on:click=|ev| ev.stop_propagation()>
                <button class="ghost icon-button" title="Close (Esc)" aria-label="Close" on:click=move |_| close()>{icon("close")}</button>
                <div class="player-title">
                    <div class="ellipsis">{move || info.get().map(|i| i.title).unwrap_or_default()}</div>
                    <div class="muted small ellipsis">{move || info.get().and_then(|i| i.subtitle).unwrap_or_default()}</div>
                </div>
                {move || ctx.me.with(|m| m.as_ref().is_some_and(|m| m.private)).then(|| view! {
                    <span class="pill" title="Private mode is on: where you stop and what you finish won't be saved">"Private"</span>
                })}
                <span class="player-method muted small" title=move || info.get().map(|i| i.reason).unwrap_or_default()>
                    {move || info.get().map(|i| format!("{}{}", if current.get_value().source.is_some() { "Premiumize · " } else { "" }, match i.method.as_str() { "direct" => "Direct", "remux" => "Repackaged", _ => "Converted" }))}
                </span>
            </div>
            <div class="player-controls" on:click=|ev| ev.stop_propagation()>
                <div class="seek">
                    <span class="time">{move || clock(now.get())}</span>
                    <div class="seek-bar">
                        <div class="seek-buffer" style=move || info.get().map(|i| format!("width: {:.2}%", (buffered.get() / i.duration.max(1.0) * 100.0).min(100.0))).unwrap_or_default()></div>
                        <input type="range" min="0" step="1" aria-label="Position"
                            max=move || info.get().map(|i| i.duration.floor().to_string()).unwrap_or_else(|| "0".into())
                            prop:value=move || now.get().floor().to_string()
                            on:change=move |ev| { if let Ok(t) = event_target_value(&ev).parse::<f64>() { seek(t) } }/>
                    </div>
                    <span class="time">{move || info.get().map(|i| format!("-{}", clock(i.duration - now.get()))).unwrap_or_default()}</span>
                </div>
                <div class="buttons">
                    {move || info.get().and_then(|i| i.previous_episode).map(|p| view! { <button class="ghost" title="Previous episode (P)" aria-label="Previous episode" on:click=move |_| go_episode(p)>{icon("prev")}</button> })}
                    <button class="ghost" title="Back 10 seconds (←)" aria-label="Back 10 seconds" on:click=move |_| seek(now.get_untracked() - 10.0)>{icon("back")}</button>
                    <button class="ghost play" title="Play / pause (space)" aria-label="Play or pause" on:click=move |_| play_pause()>{move || if paused.get() { icon("play") } else { icon("pause") }}</button>
                    <button class="ghost" title="Forward 10 seconds (→)" aria-label="Forward 10 seconds" on:click=move |_| seek(now.get_untracked() + 10.0)>{icon("fwd")}</button>
                    {move || info.get().and_then(|i| i.next_episode).map(|n| view! { <button class="ghost" title="Next episode (N)" aria-label="Next episode" on:click=move |_| go_episode(n)>{icon("next")}</button> })}
                    <button class="ghost" title="Mute (M)" aria-label="Mute" on:click=move |_| if let Some(v) = video.get_untracked() { v.set_muted(!v.muted()); muted.set(v.muted()); }>{move || if muted.get() { icon("mute") } else { icon("volume") }}</button>
                    <input class="volume" type="range" min="0" max="1" step="0.05" aria-label="Volume" prop:value=move || volume.get().to_string()
                        on:input=move |ev| { if let (Ok(n), Some(v)) = (event_target_value(&ev).parse::<f64>(), video.get_untracked()) { v.set_volume(n); volume.set(n); } }/>
                    <span class="grow"></span>
                    <div class="menu-wrap">
                        <button class="ghost" title="Subtitles (C)" class:on=move || subtitle.get().is_some() aria-label="Subtitles" on:click=move |_| menu.update(|m| *m = if *m == Some("subs") { None } else { Some("subs") })>{icon("cc")}</button>
                        {move || (menu.get() == Some("subs")).then(|| view! {
                            <div class="player-menu">
                                {move || subtitle.get().map(|_| view! {
                                    <div class="sub-timing" title="Subtitles out of step with the speech? Move them earlier or later">
                                        <span class="muted small">"Timing"</span>
                                        <button class="ghost small" aria-label="Subtitles earlier" on:click=move |_| nudge(-250)>"\u{2212}0.25 s"</button>
                                        <span class="small">{move || format!("{:+.2} s", sub_delay.get() as f64 / 1000.0)}</span>
                                        <button class="ghost small" aria-label="Subtitles later" on:click=move |_| nudge(250)>"+0.25 s"</button>
                                        {move || (sub_delay.get() != 0 && saved_sub().is_some()).then(|| view! {
                                            <button class="ghost small" title="Write this timing into the subtitle file, so it's right next time (and in other players)" on:click=save_timing>"Save to file"</button>
                                        })}
                                    </div>
                                })}
                                <div class="sub-timing" title="Subtitle size, for every video in this browser ([ and ] too)">
                                    <span class="muted small">"Size"</span>
                                    <button class="ghost small" aria-label="Smaller subtitles" on:click=move |_| step(false)>"A\u{2212}"</button>
                                    <input type="range" class="sub-size" min="0.1" max="2.5" step="0.05" prop:value=move || sub_scale.get().to_string()
                                        on:input=move |ev| { if let Ok(v) = event_target_value(&ev).parse::<f64>() { set_scale(v) } }/>
                                    <button class="ghost small" aria-label="Bigger subtitles" on:click=move |_| step(true)>"A+"</button>
                                    <span class="small">{move || format!("{:.0}%", sub_scale.get() * 100.0)}</span>
                                </div>
                                <button class="menu-item" class:selected=move || subtitle.get().is_none() on:click=move |_| set_subtitle(None)>"Off"</button>
                                {info.get().map(|i| i.subtitles.into_iter().map(|s| { let idx = s.index; view! {
                                    <button class="menu-item" class:selected=move || subtitle.get() == Some(idx) on:click=move |_| set_subtitle(Some(idx))>
                                        {track_name(&s)}{s.image.then_some(" (burned in)")}
                                    </button>
                                } }).collect_view())}
                                {move || {
                                    let list = online.get();
                                    (!list.is_empty()).then(|| view! {
                                        <div class="menu-heading">"Online"</div>
                                        {list.into_iter().map(|s| { let idx = s.index; let exact = s.codec == "exact match"; view! {
                                            <button class="menu-item" class:selected=move || subtitle.get() == Some(idx) on:click=move |_| set_subtitle(Some(idx)) title=s.title.clone()>
                                                <span class="ellipsis">{s.title.clone()}</span>
                                                {exact.then(|| view! { <span class="exact-badge" title="Made for this exact file">"exact"</span> })}
                                            </button>
                                        } }).collect_view()}
                                    })
                                }}
                            </div>
                        })}
                    </div>
                    {move || info.get().filter(|i| i.audio.len() > 1).map(|_| view! {
                        <div class="menu-wrap">
                            <button class="ghost" title="Audio" aria-label="Audio track" on:click=move |_| menu.update(|m| *m = if *m == Some("audio") { None } else { Some("audio") })>{icon("audio")}</button>
                            {move || (menu.get() == Some("audio")).then(|| view! {
                                <div class="player-menu">
                                    {info.get().map(|i| { let sel = i.audio_selected; i.audio.into_iter().map(move |a| { let idx = a.index; view! {
                                        <button class="menu-item" class:selected=move || sel == idx on:click=move |_| set_audio(idx)>{track_name(&a)}</button>
                                    } }).collect_view() })}
                                </div>
                            })}
                        </div>
                    })}
                    <div class="menu-wrap">
                        <button class="ghost" title="Crop black bars" class:on=move || !crop.get().is_empty() aria-label="Crop black bars" on:click=move |_| menu.update(|m| *m = if *m == Some("crop") { None } else { Some("crop") })>{icon("crop")}</button>
                        {move || (menu.get() == Some("crop")).then(|| view! {
                            <div class="player-menu">
                                <button class="menu-item" on:click=move |_| { menu.set(None); run_crop(None); }>"Auto crop now"</button>
                                <button class="menu-item" on:click=move |_| { menu.set(None); run_crop(Some(true)); }>"Always auto crop this title"</button>
                                <button class="menu-item" on:click=move |_| { menu.set(None); clear_crop(); if let Some(t) = info.get_untracked().and_then(|i| i.title_id) { spawn_local(async move { post_empty(&format!("/api/titles/{t}/autocrop"), &serde_json::json!({ "on": false })).await }); } }>"Normal (no crop)"</button>
                            </div>
                        })}
                    </div>
                    <button class="ghost" title="Picture in picture" aria-label="Picture in picture" on:click=move |_| if let Some(v) = video.get_untracked() { toggle_pip(&v) }>{icon("pip")}</button>
                    <button class="ghost" title="Full screen (F)" aria-label="Full screen" on:click=move |_| if let Some(s) = stage.get_untracked() { toggle_fullscreen(&s) }>{icon("full")}</button>
                </div>
            </div>
            {move || info.get().and_then(|i| i.fanart.clone()).map(|f| view! { <div class="player-backdrop" style=format!("background-image: url('{}')", img(&f, 1280)) class:hidden=move || !loading.get()></div> })}
        </div>
    }
}
