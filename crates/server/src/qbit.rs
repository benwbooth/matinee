//! qBittorrent: Matinee keeps its own login to the WebUI API, passes the API
//! through to the owner's browser (so the Torrents pages can do anything
//! qBittorrent's own web UI can), and follows `sync/maindata` itself for the
//! history log, health checks, speed windows and the free-space guard.

use crate::AppState;
use crate::auth::Owner;
use crate::error::{AppError, AppResult, bad};
use crate::events::EventInput;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, RawQuery, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::Response;
use axum::routing::any;
use axum::Router;
use chrono::Utc;
use matinee_core::Level;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

/// What Matinee knows about qBittorrent from its last sync.
#[derive(Default, Clone)]
pub struct Snapshot {
    pub connected: bool,
    pub error: Option<String>,
    pub version: Option<String>,
    pub api_version: Option<String>,
    pub torrents: HashMap<String, Map<String, Value>>,
    pub categories: Map<String, Value>,
    pub tags: Vec<String>,
    pub server_state: Map<String, Value>,
    /// The preferences Matinee checks (refreshed every minute).
    pub preferences: Map<String, Value>,
    pub synced_at: Option<chrono::DateTime<Utc>>,
}

#[derive(Clone, Default)]
pub struct Qbit {
    http: reqwest::Client,
    /// `name=value` of qBittorrent's session cookie.
    cookie: Arc<Mutex<Option<String>>>,
    login: Arc<tokio::sync::Mutex<()>>,
    snapshot: Arc<RwLock<Snapshot>>,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: reqwest::header::HeaderMap,
    pub body: Bytes,
}

impl Reply {
    pub fn json(&self) -> anyhow::Result<Value> {
        Ok(serde_json::from_slice(&self.body)?)
    }

    pub fn ok(self, what: &str) -> anyhow::Result<Reply> {
        if self.status.is_success() {
            Ok(self)
        } else {
            anyhow::bail!("qBittorrent refused {what} (HTTP {}): {}", self.status.as_u16(), String::from_utf8_lossy(&self.body).trim())
        }
    }
}

impl Qbit {
    pub fn new() -> Qbit {
        Qbit {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("HTTP client"),
            ..Default::default()
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.read().unwrap().clone()
    }

    pub fn with_snapshot<T>(&self, f: impl FnOnce(&Snapshot) -> T) -> T {
        f(&self.snapshot.read().unwrap())
    }

    fn base(state: &AppState) -> String {
        format!("{}/api/v2", state.settings.text("qbit.url").trim_end_matches('/'))
    }

    /// Forget the session (the address or login changed).
    pub fn reset(&self) {
        *self.cookie.lock().unwrap() = None;
    }

    async fn sign_in(&self, state: &AppState, stale: Option<String>) -> anyhow::Result<()> {
        let _guard = self.login.lock().await;
        // Someone else signed in while we waited.
        if self.cookie.lock().unwrap().clone() != stale {
            return Ok(());
        }
        let res = self
            .http
            .post(format!("{}/auth/login", Self::base(state)))
            .form(&[("username", state.settings.text("qbit.username")), ("password", state.settings.text("qbit.password"))])
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("can't reach qBittorrent ({})", e.without_url()))?;
        let status = res.status();
        let cookie = res
            .headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .filter_map(|v| v.split(';').next())
            .find(|kv| kv.contains('='))
            .map(str::to_owned);
        let text = res.text().await.unwrap_or_default();
        // 5.x answers 204/200 with a cookie; older ones "Ok." / "Fails.".
        match cookie {
            Some(c) if status.is_success() && text.trim() != "Fails." => {
                *self.cookie.lock().unwrap() = Some(c);
                Ok(())
            }
            _ if status == StatusCode::FORBIDDEN => anyhow::bail!("qBittorrent has banned Matinee's address after failed logins"),
            _ => anyhow::bail!("qBittorrent rejected the user name or password"),
        }
    }

    /// One API call, signing in (again) when needed.
    pub async fn call(
        &self,
        state: &AppState,
        method: Method,
        path: &str,
        query: Option<&str>,
        body: Option<(Bytes, String)>,
    ) -> anyhow::Result<Reply> {
        for attempt in 0..2 {
            let cookie = self.cookie.lock().unwrap().clone();
            if cookie.is_none() {
                self.sign_in(state, None).await?;
                continue;
            }
            let mut url = format!("{}/{}", Self::base(state), path.trim_start_matches('/'));
            if let Some(q) = query.filter(|q| !q.is_empty()) {
                url.push('?');
                url.push_str(q);
            }
            let mut req = self.http.request(method.clone(), &url).header(reqwest::header::COOKIE, cookie.clone().unwrap());
            if let Some((bytes, ctype)) = &body {
                req = req.header(reqwest::header::CONTENT_TYPE, ctype).body(bytes.clone());
            }
            let res = req.send().await.map_err(|e| anyhow::anyhow!("can't reach qBittorrent ({})", e.without_url()))?;
            let status = res.status();
            if status == StatusCode::FORBIDDEN && attempt == 0 {
                self.sign_in(state, cookie).await?;
                continue;
            }
            let headers = res.headers().clone();
            let body = res.bytes().await?;
            return Ok(Reply { status, headers, body });
        }
        anyhow::bail!("qBittorrent keeps refusing Matinee's session")
    }

    pub async fn get_json(&self, state: &AppState, path: &str, query: Option<&str>) -> anyhow::Result<Value> {
        self.call(state, Method::GET, path, query, None).await?.ok(path)?.json()
    }

    pub async fn post_form(&self, state: &AppState, path: &str, form: &[(&str, &str)]) -> anyhow::Result<Reply> {
        let body = serde_urlencoded::to_string(form)?;
        self.call(state, Method::POST, path, None, Some((body.into(), "application/x-www-form-urlencoded".into())))
            .await?
            .ok(path)
    }

    pub async fn set_preferences(&self, state: &AppState, prefs: Value) -> anyhow::Result<()> {
        self.post_form(state, "app/setPreferences", &[("json", &prefs.to_string())]).await.map(drop)
    }

    /// Follow `sync/maindata` every two seconds for as long as the server runs.
    pub fn start(state: AppState) {
        tokio::spawn(async move {
            let mut rid: i64 = 0;
            let mut prefs_at: Option<std::time::Instant> = None;
            loop {
                match state.qbit.sync_once(&state, rid).await {
                    Ok(next) => rid = next,
                    Err(e) => {
                        rid = 0;
                        let changed = {
                            let mut snap = state.qbit.snapshot.write().unwrap();
                            let was = snap.connected;
                            snap.connected = false;
                            snap.error = Some(format!("{e:#}"));
                            was
                        };
                        if changed {
                            tracing::warn!("lost qBittorrent: {e:#}");
                        }
                    }
                }
                if prefs_at.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) && state.qbit.with_snapshot(|s| s.connected) {
                    if let Err(e) = state.qbit.refresh_meta(&state).await {
                        tracing::debug!("qBittorrent preferences: {e:#}");
                    }
                    prefs_at = Some(std::time::Instant::now());
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    }

    async fn refresh_meta(&self, state: &AppState) -> anyhow::Result<()> {
        let prefs = self.get_json(state, "app/preferences", None).await?;
        let version = self.call(state, Method::GET, "app/version", None, None).await?.ok("version")?;
        let api = self.call(state, Method::GET, "app/webapiVersion", None, None).await?.ok("API version")?;
        let mut snap = self.snapshot.write().unwrap();
        snap.preferences = prefs.as_object().cloned().unwrap_or_default();
        snap.version = Some(String::from_utf8_lossy(&version.body).trim().to_owned());
        snap.api_version = Some(String::from_utf8_lossy(&api.body).trim().to_owned());
        Ok(())
    }

    /// Apply one maindata reply; returns the next `rid`.
    async fn sync_once(&self, state: &AppState, rid: i64) -> anyhow::Result<i64> {
        let data = self.get_json(state, "sync/maindata", Some(&format!("rid={rid}"))).await?;
        let events = self.apply(&data);
        for e in events {
            state.events.emit(e).await;
        }
        Ok(data.get("rid").and_then(Value::as_i64).unwrap_or(0))
    }

    /// Merge a maindata reply into the snapshot and work out what happened.
    pub fn apply(&self, data: &Value) -> Vec<EventInput> {
        let mut snap = self.snapshot.write().unwrap();
        let first = !snap.connected || snap.synced_at.is_none();
        let full = data.get("full_update").and_then(Value::as_bool).unwrap_or(false);
        let before: HashMap<String, (f64, String, String)> = snap
            .torrents
            .iter()
            .map(|(h, t)| (h.clone(), (num(t, "progress"), text(t, "state"), text(t, "name"))))
            .collect();
        if full {
            snap.torrents.clear();
            snap.categories.clear();
            snap.tags.clear();
        }
        if let Some(torrents) = data.get("torrents").and_then(Value::as_object) {
            for (hash, delta) in torrents {
                let entry = snap.torrents.entry(hash.clone()).or_default();
                if let Some(d) = delta.as_object() {
                    for (k, v) in d {
                        entry.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        let mut removed = Vec::new();
        for hash in data.get("torrents_removed").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if snap.torrents.remove(hash).is_some() {
                removed.push(hash.to_owned());
            }
        }
        if let Some(cats) = data.get("categories").and_then(Value::as_object) {
            for (k, v) in cats {
                let entry = snap.categories.entry(k.clone()).or_insert_with(|| json!({}));
                if let (Some(e), Some(d)) = (entry.as_object_mut(), v.as_object()) {
                    for (dk, dv) in d {
                        e.insert(dk.clone(), dv.clone());
                    }
                }
            }
        }
        for c in data.get("categories_removed").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            snap.categories.remove(c);
        }
        for t in data.get("tags").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !snap.tags.iter().any(|x| x == t) {
                snap.tags.push(t.to_owned());
            }
        }
        if let Some(gone) = data.get("tags_removed").and_then(Value::as_array) {
            snap.tags.retain(|t| !gone.iter().any(|g| g.as_str() == Some(t)));
        }
        if let Some(ss) = data.get("server_state").and_then(Value::as_object) {
            for (k, v) in ss {
                snap.server_state.insert(k.clone(), v.clone());
            }
        }
        snap.connected = true;
        snap.error = None;
        snap.synced_at = Some(Utc::now());
        if first {
            return Vec::new();
        }
        let mut events = Vec::new();
        for (hash, t) in &snap.torrents {
            let name = text(t, "name");
            let st = text(t, "state");
            match before.get(hash) {
                None if !full => events.push(
                    EventInput::new("download.added", Level::Info, "downloads", format!("Added torrent {name}"))
                        .data(json!({ "hash": hash, "source": "qbittorrent" })),
                ),
                Some((progress, old_state, _)) => {
                    if *progress < 1.0 && num(t, "progress") >= 1.0 {
                        events.push(
                            EventInput::new("download.completed", Level::Info, "downloads", format!("Finished downloading {name}"))
                                .data(json!({ "hash": hash, "source": "qbittorrent", "size": t.get("size") })),
                        );
                    }
                    let bad = |s: &str| s == "error" || s == "missingFiles";
                    if bad(&st) && !bad(old_state) {
                        events.push(
                            EventInput::new("download.failed", Level::Warning, "downloads", format!("{name}: {}", describe_error(&st)))
                                .data(json!({ "hash": hash, "source": "qbittorrent", "state": st })),
                        );
                    }
                }
                _ => {}
            }
        }
        for hash in removed {
            if let Some((_, _, name)) = before.get(&hash) {
                events.push(
                    EventInput::new("download.removed", Level::Info, "downloads", format!("Removed torrent {name}"))
                        .data(json!({ "hash": hash, "source": "qbittorrent" })),
                );
            }
        }
        events
    }
}

fn describe_error(state: &str) -> &'static str {
    match state {
        "missingFiles" => "its files are missing",
        _ => "qBittorrent reports an error",
    }
}

pub fn num(t: &Map<String, Value>, key: &str) -> f64 {
    t.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

pub fn text(t: &Map<String, Value>, key: &str) -> String {
    t.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Calls the browser may not pass through: Matinee owns qBittorrent's login.
fn blocked(path: &str, form: &str) -> Option<&'static str> {
    let path = path.trim_start_matches('/');
    if path.starts_with("auth/") {
        return Some("Matinee signs in to qBittorrent itself.");
    }
    if matches!(path, "app/rotateAPIKey" | "app/deleteAPIKey") {
        return Some("Matinee manages qBittorrent's access.");
    }
    if path == "app/setPreferences" {
        let json = serde_urlencoded::from_str::<Vec<(String, String)>>(form)
            .ok()
            .and_then(|kv| kv.into_iter().find(|(k, _)| k == "json"))
            .and_then(|(_, v)| serde_json::from_str::<Value>(&v).ok());
        let Some(Value::Object(prefs)) = json else { return Some("Preferences must be sent as json=...") };
        let locked = ["web_ui_username", "web_ui_password", "web_ui_api_key", "bypass_local_auth", "bypass_auth_subnet_whitelist_enabled", "bypass_auth_subnet_whitelist", "web_ui_port", "web_ui_address"];
        if prefs.keys().any(|k| locked.contains(&k.as_str())) {
            return Some("qBittorrent's login, address and port are Matinee's connection; change them in Matinee's settings and home-services instead.");
        }
    }
    None
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/qbit/{*path}", any(pass).layer(DefaultBodyLimit::max(64 * 1024 * 1024)))
}

/// `/api/qbit/<path>` → qBittorrent's `/api/v2/<path>`, for the owner only.
async fn pass(
    State(state): State<AppState>,
    Owner(_owner): Owner,
    method: Method,
    Path(path): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Response> {
    if method != Method::GET && method != Method::POST {
        return Err(AppError::NotFound);
    }
    let ctype = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    let form = if ctype.starts_with("application/x-www-form-urlencoded") { String::from_utf8_lossy(&body).into_owned() } else { String::new() };
    if let Some(reason) = blocked(&path, &form) {
        return Err(bad(reason));
    }
    let body = (method == Method::POST).then(|| (body, if ctype.is_empty() { "application/x-www-form-urlencoded".to_owned() } else { ctype }));
    let reply = state
        .qbit
        .call(&state, method, &path, query.as_deref(), body)
        .await
        .map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    let mut res = Response::builder().status(reply.status);
    for name in [reqwest::header::CONTENT_TYPE, reqwest::header::CONTENT_DISPOSITION] {
        if let Some(v) = reply.headers.get(&name) {
            res = res.header(name.as_str(), v.as_bytes());
        }
    }
    Ok(res.body(Body::from(reply.body)).map_err(anyhow::Error::from)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_cant_take_over_the_login() {
        assert!(blocked("auth/login", "").is_some());
        assert!(blocked("app/rotateAPIKey", "").is_some());
        assert!(blocked("app/setPreferences", "json=%7B%22web_ui_password%22%3A%22x%22%7D").is_some());
        assert!(blocked("app/setPreferences", "json=%7B%22dht%22%3Afalse%7D").is_none());
        assert!(blocked("torrents/info", "").is_none());
    }

    #[test]
    fn maindata_merges_and_reports_changes() {
        let q = Qbit::new();
        assert!(q.apply(&json!({"rid": 1, "full_update": true, "torrents": {"aa": {"name": "One", "progress": 0.5, "state": "downloading"}}, "server_state": {"connection_status": "connected"}})).is_empty());
        let events = q.apply(&json!({"rid": 2, "torrents": {"aa": {"progress": 1.0, "state": "uploading"}, "bb": {"name": "Two", "progress": 0.0, "state": "metaDL"}}}));
        let kinds: Vec<_> = events.iter().map(|e| e.kind().to_owned()).collect();
        assert!(kinds.contains(&"download.completed".to_owned()) && kinds.contains(&"download.added".to_owned()), "{kinds:?}");
        let events = q.apply(&json!({"rid": 3, "torrents": {"bb": {"state": "missingFiles"}}, "torrents_removed": ["aa"]}));
        let kinds: Vec<_> = events.iter().map(|e| e.kind().to_owned()).collect();
        assert_eq!(kinds, ["download.failed", "download.removed"]);
        let snap = q.snapshot();
        assert_eq!(snap.torrents.len(), 1);
        assert_eq!(text(&snap.torrents["bb"], "name"), "Two");
        assert_eq!(text(&snap.server_state, "connection_status"), "connected");
    }
}
