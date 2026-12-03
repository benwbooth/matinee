//! Matinee for native apps (the iOS app in acorn): signing in, calls to the
//! server's API with the session, what an Apple device can play (the
//! server's direct-play / remux / transcode choice depends on it), image
//! URLs and progress reports. Request and reply shapes are matinee-core's,
//! the server's own types; the app reads replies as JSON.

use matinee_core::{ClientCaps, LoginRequest, PlayRequest, ProgressReport};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

/// The session cookie the server sets at sign-in (the web app's too).
pub const COOKIE: &str = "matinee_session";

#[derive(Debug, thiserror::Error)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
pub enum MatineeError {
    /// No session, or it ended: sign in again.
    #[error("Sign in to Matinee.")]
    SignIn,
    #[error("Can't reach Matinee: {message}")]
    Offline { message: String },
    #[error("{message}")]
    Failed { message: String },
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("matinee-client").enable_all().build().expect("tokio runtime")
    })
}

/// "https://host" from whatever was typed ("host", "host:8797/", …); a bare
/// name gets the server's own port.
pub fn normalize_server(s: &str) -> String {
    let s = s.trim().trim_end_matches('/');
    if s.is_empty() {
        String::new()
    } else if s.contains("://") {
        s.to_string()
    } else if s.contains(':') {
        format!("http://{s}")
    } else {
        format!("http://{s}:8797")
    }
}

/// Why a request didn't get through: reqwest's own top line ("error sending
/// request") says nothing, the cause underneath does.
fn offline_message(e: &reqwest::Error) -> String {
    let mut causes = Vec::new();
    let mut src: Option<&dyn std::error::Error> = std::error::Error::source(e);
    while let Some(s) = src {
        let t = s.to_string();
        if !t.is_empty() && !causes.contains(&t) {
            causes.push(t);
        }
        src = s.source();
    }
    // The app puts it in context ("Can't reach Matinee… (why)").
    causes.last().cloned().unwrap_or_else(|| e.to_string())
}

/// A server's error reply in words (its own message when it sent a short one).
pub fn plain_error(status: u16, body: &str) -> String {
    let body = body.trim();
    let text = if body.is_empty() || body.len() > 300 || body.starts_with('<') || body.starts_with('{') {
        serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_else(|| match status {
                401 => "Sign in first.".to_string(),
                403 => "This account can't do that.".to_string(),
                404 => "Not found.".to_string(),
                _ => format!("The server answered {status}."),
            })
    } else {
        body.to_string()
    };
    let mut c = text.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => text,
    }
}

/// What iPhones and iPads play themselves (AVPlayer): H.264, HEVC (with
/// HDR), AAC, AC-3 and E-AC-3 in MP4 or HLS; no Matroska, VP9, Opus or FLAC
/// in video. `max_height` is the screen's (pixels).
pub fn apple_caps(max_height: u32) -> ClientCaps {
    ClientCaps {
        h264: true,
        hevc: true,
        av1: false,
        vp9: false,
        aac: true,
        ac3: true,
        eac3: true,
        opus: false,
        flac: false,
        hdr: true,
        mkv: false,
        max_height,
        max_bitrate: 0,
    }
}

/// What to play, for `POST /api/play`.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PlayTarget {
    pub title_id: Option<i64>,
    pub episode_id: Option<i64>,
    pub file_id: Option<i64>,
    /// Seconds in; none = where this person left off.
    pub start: Option<f64>,
    /// Audio stream (among audio streams).
    pub audio: Option<u32>,
    pub max_height: u32,
    /// A picture subtitle (PGS, VobSub) to burn into the video (among
    /// subtitle streams); text ones are drawn by the app.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub burn_subtitle: Option<u32>,
    /// A release to stream from Premiumize instead of a library file.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub source: Option<PlaySource>,
    /// Nothing about this playback is recorded (owners and adults).
    #[cfg_attr(feature = "uniffi", uniffi(default = false))]
    pub incognito: bool,
    /// Only if Premiumize already has `source`: never fetched or torrented.
    #[cfg_attr(feature = "uniffi", uniffi(default = false))]
    pub debrid_only: bool,
}

/// A release from an indexer search (`Source` in matinee-core).
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PlaySource {
    pub title: String,
    pub magnet: Option<String>,
    pub download: Option<String>,
    pub infohash: Option<String>,
    pub indexer_id: i64,
}

pub fn play_request(t: &PlayTarget) -> PlayRequest {
    PlayRequest {
        file_id: t.file_id,
        episode_id: t.episode_id,
        title_id: t.title_id,
        start: t.start,
        caps: apple_caps(t.max_height),
        audio: t.audio.map(|a| a as usize),
        burn_subtitle: t.burn_subtitle.map(|s| s as usize),
        // A whole-film playlist: AVPlayer shows a growing one as live.
        vod_hls: true,
        source: t.source.as_ref().map(|s| matinee_core::SourceRef {
            title: s.title.clone(),
            magnet: s.magnet.clone(),
            download: s.download.clone(),
            infohash: s.infohash.clone(),
            indexer_id: s.indexer_id,
        }),
        private: t.incognito,
        debrid_only: t.debrid_only,
        ..Default::default()
    }
}

/// One Matinee server and this device's session on it.
#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
pub struct MatineeClient {
    server: String,
    token: Mutex<String>,
    http: reqwest::Client,
}

#[cfg_attr(feature = "uniffi", uniffi::export)]
impl MatineeClient {
    /// `token` is a saved session ("" none).
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn new(server: String, token: String) -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(60))
            .user_agent(concat!("matinee-ios/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("http client");
        MatineeClient { server: normalize_server(&server), token: Mutex::new(token), http }
    }

    pub fn server(&self) -> String {
        self.server.clone()
    }

    /// The session (to keep in the Keychain, and as the cookie the image
    /// and video loads send).
    pub fn token(&self) -> String {
        self.token.lock().unwrap().clone()
    }

    pub fn sign_out(&self) {
        self.token.lock().unwrap().clear();
    }

    /// Signs in; the session is kept here and returned.
    pub async fn login(&self, username: String, password: String, device: String) -> Result<String, MatineeError> {
        let body = serde_json::to_string(&LoginRequest { username, password, device }).map_err(|e| MatineeError::Failed { message: e.to_string() })?;
        let (status, cookie, text) = self.send("POST", "/api/login", Some((body, "application/json"))).await?;
        if !(200..300).contains(&status) {
            return Err(MatineeError::Failed { message: plain_error(status, &text) });
        }
        let token = cookie.ok_or(MatineeError::Failed { message: "The server didn't start a session.".into() })?;
        *self.token.lock().unwrap() = token.clone();
        Ok(token)
    }

    /// A GET, DELETE or POST to the API (`path` like "/api/library/home");
    /// `body` is JSON. The reply's JSON ("" for none).
    pub async fn call(&self, method: String, path: String, body: Option<String>) -> Result<String, MatineeError> {
        let (status, cookie, text) = self.send(&method, &path, body.map(|b| (b, "application/json"))).await?;
        if let Some(c) = cookie {
            *self.token.lock().unwrap() = c;
        }
        match status {
            200..=299 => Ok(text),
            401 => Err(MatineeError::SignIn),
            _ => Err(MatineeError::Failed { message: plain_error(status, &text) }),
        }
    }

    /// A form POST (`form` like "hashes=abc&deleteFiles=false"), for
    /// qBittorrent's API through `/api/qbit/...`. The reply's text.
    pub async fn form(&self, path: String, form: String) -> Result<String, MatineeError> {
        let (status, _, text) = self.send("POST", &path, Some((form, "application/x-www-form-urlencoded"))).await?;
        match status {
            200..=299 => Ok(text),
            401 => Err(MatineeError::SignIn),
            _ => Err(MatineeError::Failed { message: plain_error(status, &text) }),
        }
    }

    /// Starts playing (`POST /api/play`): the server's PlayInfo as JSON.
    pub async fn play(&self, target: PlayTarget) -> Result<String, MatineeError> {
        let body = serde_json::to_string(&play_request(&target)).map_err(|e| MatineeError::Failed { message: e.to_string() })?;
        self.call("POST".into(), "/api/play".into(), Some(body)).await
    }

    /// Where this person is in a file (`POST /api/progress`).
    pub async fn progress(&self, file_id: i64, position: f64, duration: f64, ended: bool, session: Option<String>) -> Result<(), MatineeError> {
        let body = serde_json::to_string(&ProgressReport { file_id, position, duration, ended, session }).map_err(|e| MatineeError::Failed { message: e.to_string() })?;
        self.call("POST".into(), "/api/progress".into(), Some(body)).await.map(|_| ())
    }

    /// Ends a playing session (the server stops its transcode).
    pub async fn stop(&self, session: String) -> Result<(), MatineeError> {
        self.call("DELETE".into(), format!("/api/play/{session}"), None).await.map(|_| ())
    }

    /// An image through the server's resizing cache (needs the session cookie).
    pub fn image_url(&self, src: String, width: u32) -> String {
        if src.is_empty() {
            return String::new();
        }
        let enc: String = src
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect();
        format!("{}/api/img?src={enc}&w={}", self.server, width.max(1))
    }

    /// A server path ("/api/stream/…") as a full URL.
    pub fn absolute(&self, path: String) -> String {
        if path.contains("://") { path } else { format!("{}{path}", self.server) }
    }
}

impl MatineeClient {
    async fn send(&self, method: &str, path: &str, body: Option<(String, &str)>) -> Result<(u16, Option<String>, String), MatineeError> {
        if self.server.is_empty() {
            return Err(MatineeError::Failed { message: "No server set.".into() });
        }
        let url = format!("{}{path}", self.server);
        let method = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| MatineeError::Failed { message: e.to_string() })?;
        let token = self.token();
        let mut req = self.http.request(method, &url);
        if !token.is_empty() {
            req = req.header("Cookie", format!("{COOKIE}={token}"));
        }
        if let Some((b, ctype)) = body {
            req = req.header("Content-Type", ctype).body(b);
        }
        let fut = async move {
            let resp = req.send().await.map_err(|e| MatineeError::Offline { message: offline_message(&e) })?;
            let status = resp.status().as_u16();
            let cookie = resp
                .headers()
                .get_all("set-cookie")
                .iter()
                .filter_map(|v| v.to_str().ok())
                .find_map(|c| c.split(';').next()?.trim().strip_prefix(&format!("{COOKIE}=")).map(str::to_string))
                .filter(|t| !t.is_empty());
            let text = resp.text().await.unwrap_or_default();
            Ok((status, cookie, text))
        };
        runtime().spawn(fut).await.map_err(|e| MatineeError::Failed { message: e.to_string() })?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_typed_loosely() {
        assert_eq!(normalize_server("nas"), "http://nas:8797");
        assert_eq!(normalize_server("nas:9000/"), "http://nas:9000");
        assert_eq!(normalize_server("https://m.example.org/"), "https://m.example.org");
    }

    #[test]
    fn apple_devices_never_get_matroska() {
        let r = play_request(&PlayTarget { title_id: Some(3), max_height: 1206, ..Default::default() });
        assert!(r.caps.h264 && r.caps.hevc && !r.caps.mkv && !r.caps.opus);
        assert_eq!(r.title_id, Some(3));
    }

    #[test]
    fn server_errors_in_words() {
        assert_eq!(plain_error(400, r#"{"error":"that user name and password don't match."}"#), "That user name and password don't match.");
        assert_eq!(plain_error(404, ""), "Not found.");
    }

    #[test]
    fn image_urls_escape_the_source() {
        let c = MatineeClient::new("https://m.example.org".into(), String::new());
        assert_eq!(c.image_url("https://img/a b.jpg".into(), 300), "https://m.example.org/api/img?src=https%3A%2F%2Fimg%2Fa%20b.jpg&w=300");
    }
}
