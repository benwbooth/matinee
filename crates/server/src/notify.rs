//! Phone notifications: Web Push straight to subscribed browsers (no extra
//! app), and ntfy too when it's set up. Request notifications carry
//! Approve / Deny buttons that work without signing in (a per-request secret).
//! Same design as screentime's.

use crate::auth::User;
use crate::error::{bad, AppResult};
use crate::AppState;
use anyhow::{Context, Result};
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64ct::{Base64UrlUnpadded, Encoding};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use web_push_native::jwt_simple::algorithms::ES256KeyPair;
use web_push_native::{p256::PublicKey, Auth, WebPushBuilder};

fn http() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(15)).build().expect("HTTP client")
}

/// The server's VAPID key pair, made once and kept in the data folder.
fn vapid_keypair(state: &AppState) -> Result<ES256KeyPair> {
    let path = state.config.data_dir.join("vapid.key");
    if let Ok(saved) = std::fs::read_to_string(&path) {
        let bytes = Base64UrlUnpadded::decode_vec(saved.trim()).map_err(|e| anyhow::anyhow!("{e}"))?;
        return ES256KeyPair::from_bytes(&bytes).map_err(|e| anyhow::anyhow!("{e}"));
    }
    let kp = ES256KeyPair::generate();
    std::fs::write(&path, Base64UrlUnpadded::encode_string(&kp.to_bytes()))?;
    Ok(kp)
}

pub fn public_key(state: &AppState) -> Result<String> {
    use web_push_native::p256::elliptic_curve::sec1::ToEncodedPoint;
    let kp = vapid_keypair(state)?;
    let secret = web_push_native::p256::SecretKey::from_slice(&kp.to_bytes())?;
    Ok(Base64UrlUnpadded::encode_string(secret.public_key().to_encoded_point(false).as_bytes()))
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Subscription {
    pub endpoint: String,
    pub keys: SubscriptionKeys,
    /// "iPhone", "Android"... so people can tell their devices apart.
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SubscriptionKeys {
    pub p256dh: String,
    pub auth: String,
}

fn builder_for(endpoint: &str, p256dh: &str, auth: &str) -> Result<WebPushBuilder> {
    let key = Base64UrlUnpadded::decode_vec(p256dh).map_err(|e| anyhow::anyhow!("p256dh: {e}"))?;
    let auth = Base64UrlUnpadded::decode_vec(auth).map_err(|e| anyhow::anyhow!("auth: {e}"))?;
    anyhow::ensure!(auth.len() == 16, "auth secret must be 16 bytes");
    Ok(WebPushBuilder::new(endpoint.parse().context("endpoint")?, PublicKey::from_sec1_bytes(&key).context("p256dh")?, Auth::clone_from_slice(&auth)))
}

/// What the service worker turns into a notification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Payload {
    pub title: String,
    pub body: String,
    /// Opened when the notification is tapped.
    pub url: String,
    pub tag: Option<String>,
    pub image: Option<String>,
    /// Buttons: the service worker POSTs to the URL (Android shows two).
    pub actions: Vec<PayloadAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PayloadAction {
    pub title: String,
    pub url: String,
}

fn public_url(state: &AppState) -> String {
    state.settings.text("general.public_url").trim_end_matches('/').to_owned()
}

/// Web Push for an event, to those of these people who want that event.
pub async fn send(state: &AppState, users: &[i64], event: &str, payload: &Payload) -> usize {
    let mut wanted = Vec::new();
    for u in users {
        let prefs: Option<String> = sqlx::query_scalar("SELECT notify_events FROM user_rules WHERE user_id = ?").bind(u).fetch_optional(&state.db).await.ok().flatten().flatten();
        let on = match prefs.and_then(|p| serde_json::from_str::<Vec<String>>(&p).ok()) {
            Some(list) => list.iter().any(|e| e == event),
            None => true,
        };
        if on {
            wanted.push(*u);
        }
    }
    push(state, &wanted, payload).await
}

/// The last time sending a notification failed, and why (cleared by a success).
pub static LAST_FAILURE: std::sync::Mutex<Option<(chrono::DateTime<chrono::Utc>, String)>> = std::sync::Mutex::new(None);

/// Web Push to these people's browsers. Gone subscriptions are dropped.
pub async fn push(state: &AppState, users: &[i64], payload: &Payload) -> usize {
    match push_inner(state, users, payload).await {
        Ok(n) => {
            if n > 0 {
                *LAST_FAILURE.lock().unwrap() = None;
            }
            n
        }
        Err(e) => {
            tracing::warn!("web push failed: {e:#}");
            *LAST_FAILURE.lock().unwrap() = Some((chrono::Utc::now(), format!("{e:#}")));
            0
        }
    }
}

async fn push_inner(state: &AppState, users: &[i64], payload: &Payload) -> Result<usize> {
    if users.is_empty() {
        return Ok(0);
    }
    let list = users.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let subs: Vec<(i64, String, String, String)> = sqlx::query_as(&format!("SELECT id, endpoint, p256dh, auth FROM push_subscriptions WHERE user_id IN ({list})")).fetch_all(&state.db).await?;
    if subs.is_empty() {
        return Ok(0);
    }
    let body = serde_json::to_vec(payload)?;
    let contact = {
        let url = public_url(state);
        if url.starts_with("https://") { url } else { "mailto:matinee@example.invalid".into() }
    };
    // The key pair isn't Send: build every request before awaiting.
    let built: Vec<(i64, Result<http::Request<Vec<u8>>>)> = {
        let kp = vapid_keypair(state)?;
        subs.into_iter()
            .map(|(id, endpoint, p256dh, auth)| (id, builder_for(&endpoint, &p256dh, &auth).and_then(|b| b.with_vapid(&kp, &contact).build(body.clone()).map_err(|e| anyhow::anyhow!("{e}")))))
            .collect()
    };
    let client = http();
    let mut delivered = 0;
    for (id, request) in built {
        let result = async {
            let (parts, body) = request?.into_parts();
            let mut req = client.post(parts.uri.to_string()).body(body).header("Urgency", "high");
            for (name, value) in parts.headers.iter() {
                req = req.header(name, value);
            }
            Ok::<_, anyhow::Error>(req.send().await?)
        }
        .await;
        match result {
            Ok(r) if r.status().is_success() => delivered += 1,
            Ok(r) if matches!(r.status().as_u16(), 404 | 410) => {
                sqlx::query("DELETE FROM push_subscriptions WHERE id = ?").bind(id).execute(&state.db).await?;
            }
            Ok(r) => tracing::warn!(id, status = %r.status(), "push rejected"),
            Err(e) => tracing::warn!(id, "push failed: {e:#}"),
        }
    }
    Ok(delivered)
}

/// An ntfy message (when an ntfy topic is set), with optional action buttons.
pub async fn ntfy(state: &AppState, title: &str, body: &str, click: Option<&str>, actions: &[(String, String)], priority: &str) {
    let url = state.settings.text("notify.ntfy_url");
    if url.is_empty() {
        return;
    }
    let token = state.settings.text("notify.ntfy_token");
    let reply = reply_url(state);
    let auth = if token.is_empty() { String::new() } else { format!(", headers.Authorization=Bearer {token}") };
    // Buttons answer through ntfy itself, so they work from anywhere.
    let acts: Vec<String> = actions.iter().map(|(label, body)| format!("http, {label}, {reply}, method=POST, body={body}{auth}, clear=true")).collect();
    let mut req = http().post(&url).header("Title", title).header("Priority", priority).header("Tags", "clapper").body(body.to_owned());
    if let Some(c) = click {
        req = req.header("Click", c);
    }
    if !acts.is_empty() {
        req = req.header("Actions", acts.join("; "));
    }
    if !token.is_empty() {
        req = req.bearer_auth(&token);
    }
    if let Err(e) = req.send().await.and_then(|r| r.error_for_status()) {
        tracing::warn!("ntfy failed: {e:#}");
    }
}

fn reply_url(state: &AppState) -> String {
    let r = state.settings.text("notify.ntfy_reply_url");
    if r.is_empty() { format!("{}-answers", state.settings.text("notify.ntfy_url").trim_end_matches('/')) } else { r }
}

/// Follows the ntfy reply topic and applies button presses. Runs for as long as the server does.
pub fn follow_replies(state: AppState) {
    tokio::spawn(async move {
        let mut backoff = Duration::from_secs(5);
        loop {
            if state.settings.text("notify.ntfy_url").is_empty() {
                tokio::time::sleep(Duration::from_secs(60)).await;
                continue;
            }
            match follow_once(&state).await {
                Ok(()) => backoff = Duration::from_secs(5),
                Err(e) => {
                    tracing::warn!("ntfy reply stream: {e:#}");
                    backoff = (backoff * 2).min(Duration::from_secs(120));
                }
            }
            tokio::time::sleep(backoff).await;
        }
    });
}

async fn follow_once(state: &AppState) -> Result<()> {
    let since_path = state.config.data_dir.join("ntfy-since");
    let since = std::fs::read_to_string(&since_path).unwrap_or_else(|_| "10m".into());
    let mut req = reqwest::Client::new().get(format!("{}/json", reply_url(state))).query(&[("since", since.trim())]);
    let token = state.settings.text("notify.ntfy_token");
    if !token.is_empty() {
        req = req.bearer_auth(token);
    }
    let mut resp = req.send().await?.error_for_status()?;
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        buf.extend_from_slice(&chunk);
        while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=pos).collect();
            #[derive(Deserialize)]
            struct Ev {
                id: String,
                event: String,
                #[serde(default)]
                message: String,
            }
            let Ok(ev) = serde_json::from_slice::<Ev>(&line) else { continue };
            if ev.event == "message" {
                // "req:<id>:<token>:<action>"
                let parts: Vec<&str> = ev.message.trim().split(':').collect();
                if let ["req", id, token, action] = parts.as_slice() {
                    if let Ok(id) = id.parse::<i64>() {
                        match crate::requests::act_with_token(state, id, token, action).await {
                            Ok(msg) => ntfy(state, &msg, "", None, &[], "low").await,
                            Err(e) => tracing::warn!("ntfy button for request {id}: {e:?}"),
                        }
                    }
                }
            }
            let _ = std::fs::write(&since_path, &ev.id);
        }
    }
    Ok(())
}

// ---------- Subscriptions (any signed-in person) ----------

async fn vapid(State(state): State<AppState>, _user: User) -> AppResult<Json<String>> {
    Ok(Json(public_key(&state)?))
}

async fn subscribe(State(state): State<AppState>, user: User, Json(sub): Json<Subscription>) -> AppResult<StatusCode> {
    if !sub.endpoint.starts_with("https://") {
        return Err(bad("That push address isn't https."));
    }
    builder_for(&sub.endpoint, &sub.keys.p256dh, &sub.keys.auth).map_err(|e| bad(format!("That subscription won't work: {e}")))?;
    sqlx::query(
        "INSERT INTO push_subscriptions (user_id, endpoint, p256dh, auth, created_at, label) VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (endpoint) DO UPDATE SET user_id = excluded.user_id, p256dh = excluded.p256dh, auth = excluded.auth, label = excluded.label",
    )
    .bind(user.id)
    .bind(&sub.endpoint)
    .bind(&sub.keys.p256dh)
    .bind(&sub.keys.auth)
    .bind(crate::family::now_text())
    .bind(sub.label.chars().take(40).collect::<String>())
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn devices(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<matinee_core::PushDevice>>> {
    let rows: Vec<(i64, String, String)> = sqlx::query_as("SELECT id, label, created_at FROM push_subscriptions WHERE user_id = ? ORDER BY id").bind(user.id).fetch_all(&state.db).await?;
    Ok(Json(rows.into_iter().map(|(id, label, created_at)| matinee_core::PushDevice { id, label: if label.is_empty() { "A browser".into() } else { label }, created_at }).collect()))
}

async fn remove_device(State(state): State<AppState>, user: User, axum::extract::Path(id): axum::extract::Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM push_subscriptions WHERE id = ? AND user_id = ?").bind(id).bind(user.id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_prefs(State(state): State<AppState>, user: User) -> AppResult<Json<matinee_core::NotifyPrefs>> {
    let saved: Option<String> = sqlx::query_scalar("SELECT notify_events FROM user_rules WHERE user_id = ?").bind(user.id).fetch_optional(&state.db).await?.flatten();
    let events = saved.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| matinee_core::NOTIFY_EVENTS.iter().map(|(k, _)| k.to_string()).collect());
    Ok(Json(matinee_core::NotifyPrefs { events }))
}

async fn put_prefs(State(state): State<AppState>, user: User, Json(p): Json<matinee_core::NotifyPrefs>) -> AppResult<StatusCode> {
    let events: Vec<String> = p.events.into_iter().filter(|e| matinee_core::NOTIFY_EVENTS.iter().any(|(k, _)| k == e)).collect();
    sqlx::query("INSERT INTO user_rules (user_id, notify_events) VALUES (?, ?) ON CONFLICT (user_id) DO UPDATE SET notify_events = excluded.notify_events")
        .bind(user.id)
        .bind(serde_json::to_string(&events).map_err(anyhow::Error::from)?)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn test(State(state): State<AppState>, user: User) -> AppResult<Json<usize>> {
    let n = push(&state, &[user.id], &Payload { title: "Matinee".into(), body: "Notifications work on this device.".into(), url: format!("{}/", public_url(&state)), ..Default::default() }).await;
    Ok(Json(n))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/push/key", get(vapid))
        .route("/api/push/subscribe", post(subscribe))
        .route("/api/push/test", post(test))
        .route("/api/push/devices", get(devices))
        .route("/api/push/devices/{id}", axum::routing::delete(remove_device))
        .route("/api/notifications", get(get_prefs).put(put_prefs))
}
