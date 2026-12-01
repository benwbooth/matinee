//! A Jellyfin-compatible API under /jellyfin, so the Jellyfin apps (the
//! official iOS app, Swiftfin, Infuse) work against Matinee: sign in with a
//! Matinee account, browse, play, resume, mark watched. Matinee's own rules
//! and playback decisions stay behind it. Jellyfin's web client is served at
//! /jellyfin/web (the official iOS app is a wrapper around it).
//!
//! Jellyfin clients don't agree on path case, so paths are lowercased before
//! routing; query keys are matched case-insensitively too.

mod items;
mod play;

use crate::auth::User;
use crate::error::{bad, AppError, AppResult};
use crate::events::EventInput;
use crate::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use matinee_core::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use tower::ServiceExt;

/// The Jellyfin version Matinee says it is (clients pick endpoints by it).
pub const VERSION: &str = "10.11.11";

/// The whole Jellyfin API as a service to mount at /jellyfin: paths are
/// lowercased before routing, and every reply allows cross-origin use.
pub fn service(state: AppState) -> axum::routing::RouterIntoService<axum::body::Body> {
    Router::new().fallback_service(tower::ServiceBuilder::new().map_request(rewrite).map_response(cors).service(inner(state))).into_service()
}

fn inner(state: AppState) -> Router {
    Router::new()
        .route("/", get(|| async { axum::response::Redirect::temporary("/jellyfin/web/") }))
        .route("/__cors", axum::routing::options(no_content))
        .route("/system/info/public", get(system_info_public))
        .route("/system/info", get(system_info))
        .route("/system/ping", get(|| async { Json("Jellyfin Server") }).post(|| async { Json("Jellyfin Server") }))
        .route("/system/endpoint", get(|| async { Json(json!({ "IsLocal": true, "IsInNetwork": true })) }))
        .route("/users/public", get(|| async { Json(json!([])) }))
        .route("/users/authenticatebyname", post(authenticate))
        .route("/users/me", get(me))
        .route("/users", get(users))
        .route("/users/{id}", get(user))
        .route("/sessions/logout", post(logout))
        .route("/sessions", get(sessions))
        .route("/sessions/capabilities", post(no_content))
        .route("/sessions/capabilities/full", post(no_content))
        .route("/quickconnect/enabled", get(|| async { Json(false) }))
        .route("/branding/configuration", get(|| async { Json(json!({ "LoginDisclaimer": "", "CustomCss": "", "SplashscreenEnabled": false })) }))
        .route("/branding/css", get(|| async { ([(header::CONTENT_TYPE, "text/css")], "") }))
        .route("/branding/css.css", get(|| async { ([(header::CONTENT_TYPE, "text/css")], "") }))
        .route("/displaypreferences/{id}", get(display_prefs).post(no_content))
        .route("/localization/cultures", get(|| async { Json(json!([{ "Name": "English", "DisplayName": "English", "TwoLetterISOLanguageName": "en", "ThreeLetterISOLanguageName": "eng", "ThreeLetterISOLanguageNames": ["eng"] }])) }))
        .route("/localization/countries", get(|| async { Json(json!([{ "Name": "US", "DisplayName": "United States", "TwoLetterISORegionName": "US", "ThreeLetterISORegionName": "USA" }])) }))
        .route("/localization/parentalratings", get(|| async { Json(json!([])) }))
        .route("/localization/options", get(|| async { Json(json!([{ "Name": "English", "Value": "en-US" }])) }))
        .route("/plugins", get(|| async { Json(json!([])) }))
        .route("/web/configurationpages", get(|| async { Json(json!([])) }))
        .route("/livetv/info", get(|| async { Json(json!({ "Services": [], "IsEnabled": false, "EnabledUsers": [] })) }))
        .route("/livetv/channels", get(empty_items))
        .route("/livetv/programs/recommended", get(empty_items))
        .route("/socket", get(socket))
        .route("/syncplay/list", get(|| async { Json(json!([])) }))
        .route("/studios", get(empty_items))
        .route("/persons", get(empty_items))
        .route("/playback/bitratetest", get(bitrate_test))
        .merge(items::routes())
        .merge(play::routes())
        .route("/web", get(|| async { axum::response::Redirect::permanent("/jellyfin/web/") }))
        .route("/web/", get(web_file))
        .route("/web/{*path}", get(web_file))
        .fallback(|req: Request| async move {
            tracing::debug!("jellyfin: no route for {} {}", req.method(), req.uri());
            AppError::NotFound
        })
        .with_state(state)
}

/// Lowercases the path (not the query; not the web client's file names) and
/// sends CORS preflights to their own route.
fn rewrite(mut req: Request) -> Request {
    let uri = req.uri().clone();
    let path = if uri.path().is_empty() { "/" } else { uri.path() };
    let lower = path.to_lowercase();
    let path = if req.method() == Method::OPTIONS {
        "/__cors".to_owned()
    } else if lower.starts_with("/web/") && !lower.starts_with("/web/configurationpages") {
        format!("/web/{}", &path[5..])
    } else {
        lower
    };
    let new = match uri.query() {
        Some(q) => format!("{path}?{q}"),
        None => path,
    };
    *req.uri_mut() = new.parse::<Uri>().unwrap_or_else(|_| Uri::from_static("/"));
    req
}

fn cors(mut res: Response) -> Response {
    let h = res.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("*"));
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, DELETE, PUT, PATCH, OPTIONS, HEAD"));
    // Jellyfin's web client needs what Jellyfin allows it (Cast SDK, inline
    // styles, blob: media), not Matinee's own stricter policy.
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'self' blob: data: https://www.gstatic.com; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval' blob: https://www.gstatic.com; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; media-src 'self' blob: https:; connect-src 'self' ws: wss: https:; worker-src 'self' blob:; frame-ancestors 'none'"),
    );
    res
}

async fn no_content() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn empty_items() -> Json<Value> {
    Json(json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 }))
}

// ---------- Ids ----------

/// Jellyfin ids are 32 hex digits; Matinee's are numbers. kind(2) a(14) b(16).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Jid {
    Title(i64),
    Season(i64, i64),
    Episode(i64),
    /// 1 movies, 2 shows, 3 sports
    View(i64),
    Person(i64),
    User(i64),
    File(i64),
}

impl Jid {
    pub fn enc(self) -> String {
        let (k, a, b) = match self {
            Jid::Title(t) => (1, t, 0),
            Jid::Season(t, s) => (2, t, s),
            Jid::Episode(e) => (3, e, 0),
            Jid::View(v) => (4, v, 0),
            Jid::Person(p) => (5, p, 0),
            Jid::User(u) => (6, u, 0),
            Jid::File(f) => (7, f, 0),
        };
        format!("{k:02x}{:014x}{:016x}", a as u64 & 0x00ff_ffff_ffff_ffff, b as u64)
    }

    pub fn parse(s: &str) -> Option<Jid> {
        let s: String = s.chars().filter(|c| *c != '-').collect::<String>().to_lowercase();
        if s.len() != 32 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let k = u8::from_str_radix(&s[..2], 16).ok()?;
        let a = i64::from_str_radix(&s[2..16], 16).ok()?;
        let b = u64::from_str_radix(&s[16..], 16).ok()? as i64;
        Some(match k {
            1 => Jid::Title(a),
            2 => Jid::Season(a, b),
            3 => Jid::Episode(a),
            4 => Jid::View(a),
            5 => Jid::Person(a),
            6 => Jid::User(a),
            7 => Jid::File(a),
            _ => return None,
        })
    }
}

/// Dashed form some fields use (UserData.Key).
pub fn dashed(id: &str) -> String {
    format!("{}-{}-{}-{}-{}", &id[..8], &id[8..12], &id[12..16], &id[16..20], &id[20..])
}

/// This server's id (made once, kept in the data folder).
pub fn server_id(state: &AppState) -> String {
    let path = state.config.data_dir.join("jellyfin-server-id");
    if let Ok(id) = std::fs::read_to_string(&path) {
        let id = id.trim().to_owned();
        if id.len() == 32 {
            return id;
        }
    }
    let id = crate::auth::new_token()[..32].to_owned();
    let _ = std::fs::write(&path, &id);
    id
}

// ---------- Query parameters (case-insensitive keys) ----------

pub struct Params(pub HashMap<String, String>);

impl Params {
    pub fn from_uri(uri: &Uri) -> Params {
        Params(url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes()).map(|(k, v)| (k.to_lowercase(), v.into_owned())).collect())
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.0.get(k).map(String::as_str).filter(|v| !v.is_empty())
    }
    pub fn list(&self, k: &str) -> Vec<String> {
        self.get(k).map(|v| v.split([',', '|']).map(|x| x.trim().to_owned()).filter(|x| !x.is_empty()).collect()).unwrap_or_default()
    }
    pub fn num(&self, k: &str) -> Option<i64> {
        self.get(k).and_then(|v| v.parse().ok())
    }
    pub fn flag(&self, k: &str) -> Option<bool> {
        self.get(k).map(|v| v.eq_ignore_ascii_case("true"))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Params {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> AppResult<Params> {
        Ok(Params::from_uri(&parts.uri))
    }
}

// ---------- Auth ----------

/// `MediaBrowser Client="x", Device="y", DeviceId="z", Version="1", Token="t"`
pub fn parse_auth_header(v: &str) -> HashMap<String, String> {
    let v = v.trim();
    let v = v.split_once(' ').filter(|(scheme, _)| scheme.eq_ignore_ascii_case("mediabrowser") || scheme.eq_ignore_ascii_case("emby")).map(|(_, r)| r).unwrap_or(v);
    let mut out = HashMap::new();
    for part in v.split(',') {
        if let Some((k, val)) = part.split_once('=') {
            let val = val.trim().trim_matches('"');
            let val = url::form_urlencoded::parse(format!("x={}", val.replace('+', "%2B")).as_bytes()).next().map(|(_, v)| v.into_owned()).unwrap_or_else(|| val.to_owned());
            out.insert(k.trim().to_lowercase(), val);
        }
    }
    out
}

/// Who's calling: the device's description and, when signed in, its token.
pub struct Client {
    pub client: String,
    pub device: String,
    pub device_id: String,
    pub version: String,
    pub token: Option<String>,
}

pub fn client_of(headers: &HeaderMap, uri: &Uri) -> Client {
    let mut a = HashMap::new();
    for h in ["authorization", "x-emby-authorization"] {
        if let Some(v) = headers.get(h).and_then(|v| v.to_str().ok()) {
            if v.to_lowercase().starts_with("mediabrowser") || v.to_lowercase().starts_with("emby") || h == "x-emby-authorization" {
                a.extend(parse_auth_header(v));
            }
        }
    }
    let p = Params::from_uri(uri);
    let token = a
        .get("token")
        .cloned()
        .or_else(|| headers.get("x-emby-token").and_then(|v| v.to_str().ok()).map(str::to_owned))
        .or_else(|| headers.get("x-mediabrowser-token").and_then(|v| v.to_str().ok()).map(str::to_owned))
        .or_else(|| p.get("api_key").or(p.get("apikey")).map(str::to_owned))
        .filter(|t| !t.is_empty());
    Client {
        client: a.get("client").cloned().unwrap_or_else(|| "Jellyfin app".into()),
        device: a.get("device").cloned().unwrap_or_default(),
        device_id: a.get("deviceid").cloned().or_else(|| p.get("deviceid").map(str::to_owned)).unwrap_or_default(),
        version: a.get("version").cloned().unwrap_or_default(),
        token,
    }
}

/// A signed-in Jellyfin client.
pub struct Jf {
    pub user: User,
    pub client: Client,
}

impl FromRequestParts<AppState> for Jf {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<Jf> {
        let client = client_of(&parts.headers, &parts.uri);
        let token = client.token.clone().ok_or(AppError::Unauthorized)?;
        let user = crate::auth::session_user(state, &token).await?;
        Ok(Jf { user, client })
    }
}

/// The library is for grown-ups until family rules arrive (as in the web app).
pub fn grown_up(jf: &Jf) -> AppResult<()> {
    if matches!(jf.user.role, Role::Kid | Role::Guest) { Err(AppError::Forbidden) } else { Ok(()) }
}

// ---------- System ----------

fn origin(headers: &HeaderMap) -> String {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("localhost");
    let scheme = if crate::auth::is_https(headers) { "https" } else { "http" };
    format!("{scheme}://{host}/jellyfin")
}

fn public_info(state: &AppState, headers: &HeaderMap) -> Value {
    json!({
        "LocalAddress": origin(headers),
        "ServerName": "Matinee",
        "Version": VERSION,
        "ProductName": "Jellyfin Server",
        "OperatingSystem": "",
        "Id": server_id(state),
        "StartupWizardCompleted": true,
    })
}

async fn system_info_public(State(state): State<AppState>, headers: HeaderMap) -> Json<Value> {
    Json(public_info(&state, &headers))
}

async fn system_info(State(state): State<AppState>, headers: HeaderMap, _jf: Jf) -> Json<Value> {
    let mut v = public_info(&state, &headers);
    let extra = json!({
        "OperatingSystemDisplayName": "", "HasPendingRestart": false, "IsShuttingDown": false, "SupportsLibraryMonitor": true,
        "WebSocketPortNumber": 8096, "CompletedInstallations": [], "CanSelfRestart": false, "CanLaunchWebBrowser": false,
        "ProgramDataPath": "/data", "WebPath": "/jellyfin/web", "ItemsByNamePath": "/data", "CachePath": "/data", "LogPath": "/data",
        "InternalMetadataPath": "/data", "TranscodingTempPath": "/data/transcode", "CastReceiverApplications": [],
        "HasUpdateAvailable": false, "EncoderLocation": "System", "SystemArchitecture": "X64", "PackageName": "matinee",
    });
    if let (Some(a), Some(b)) = (v.as_object_mut(), extra.as_object()) {
        a.extend(b.clone());
    }
    Json(v)
}

// ---------- Users ----------

pub async fn user_dto(state: &AppState, id: i64) -> AppResult<Value> {
    let (username, display, role, password, last_seen): (String, String, String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT username, display_name, role, password_hash, last_seen FROM users WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let owner = role == "owner";
    let _ = username;
    Ok(json!({
        "Name": display, "ServerId": server_id(state), "Id": Jid::User(id).enc(),
        "HasPassword": password.is_some(), "HasConfiguredPassword": password.is_some(), "HasConfiguredEasyPassword": false,
        "EnableAutoLogin": false, "LastLoginDate": last_seen, "LastActivityDate": last_seen,
        "Configuration": {
            "PlayDefaultAudioTrack": true, "SubtitleLanguagePreference": "", "DisplayMissingEpisodes": false, "GroupedFolders": [],
            "SubtitleMode": "Default", "DisplayCollectionsView": false, "EnableLocalPassword": false, "OrderedViews": [],
            "LatestItemsExcludes": [], "MyMediaExcludes": [], "HidePlayedInLatest": true, "RememberAudioSelections": true,
            "RememberSubtitleSelections": true, "EnableNextEpisodeAutoPlay": true, "CastReceiverId": "F007D354",
        },
        "Policy": {
            "IsAdministrator": owner, "IsHidden": true, "EnableCollectionManagement": false, "EnableSubtitleManagement": false,
            "EnableLyricManagement": false, "IsDisabled": false, "BlockedTags": [], "AllowedTags": [], "EnableUserPreferenceAccess": true,
            "AccessSchedules": [], "BlockUnratedItems": [], "EnableRemoteControlOfOtherUsers": false, "EnableSharedDeviceControl": false,
            "EnableRemoteAccess": true, "EnableLiveTvManagement": false, "EnableLiveTvAccess": false, "EnableMediaPlayback": true,
            "EnableAudioPlaybackTranscoding": true, "EnableVideoPlaybackTranscoding": true, "EnablePlaybackRemuxing": true,
            "ForceRemoteSourceTranscoding": false, "EnableContentDeletion": false, "EnableContentDeletionFromFolders": [],
            "EnableContentDownloading": true, "EnableSyncTranscoding": false, "EnableMediaConversion": false, "EnabledDevices": [],
            "EnableAllDevices": true, "EnabledChannels": [], "EnableAllChannels": false, "EnabledFolders": [], "EnableAllFolders": true,
            "InvalidLoginAttemptCount": 0, "LoginAttemptsBeforeLockout": -1, "MaxActiveSessions": 0, "EnablePublicSharing": false,
            "BlockedMediaFolders": [], "BlockedChannels": [], "RemoteClientBitrateLimit": 0,
            "AuthenticationProviderId": "Matinee", "PasswordResetProviderId": "Matinee", "SyncPlayAccess": "None",
        },
    }))
}

fn session_dto(state: &AppState, user_id: i64, name: &str, c: &Client, session: i64) -> Value {
    json!({
        "PlayState": { "CanSeek": false, "IsPaused": false, "IsMuted": false, "RepeatMode": "RepeatNone", "PlaybackOrder": "Default" },
        "AdditionalUsers": [], "Capabilities": { "PlayableMediaTypes": [], "SupportedCommands": [], "SupportsMediaControl": false, "SupportsPersistentIdentifier": true },
        "RemoteEndPoint": "", "PlayableMediaTypes": [], "Id": format!("{session:032x}"), "UserId": Jid::User(user_id).enc(), "UserName": name,
        "Client": c.client, "LastActivityDate": Utc::now().to_rfc3339(), "LastPlaybackCheckIn": "0001-01-01T00:00:00.0000000Z",
        "DeviceName": c.device, "DeviceId": c.device_id, "ApplicationVersion": c.version, "IsActive": true,
        "SupportsMediaControl": false, "SupportsRemoteControl": false, "NowPlayingQueue": [], "NowPlayingQueueFullItems": [],
        "HasCustomDeviceName": false, "ServerId": server_id(state), "SupportedCommands": [],
    })
}

/// Sign in with a Matinee account (password; or the PIN for an account without one).
async fn authenticate(State(state): State<AppState>, headers: HeaderMap, uri: Uri, Json(body): Json<Value>) -> AppResult<Json<Value>> {
    let c = client_of(&headers, &uri);
    let username = body.get("Username").or(body.get("username")).and_then(Value::as_str).unwrap_or_default().trim().to_lowercase();
    let pw = body.get("Pw").or(body.get("pw")).or(body.get("Password")).and_then(Value::as_str).unwrap_or_default().to_owned();
    let key = format!("login:{username}");
    state.throttle.check(&key)?;
    // Accept the display name too: Jellyfin apps show and send that.
    let row: Option<(i64, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, display_name, password_hash, pin_hash FROM users WHERE (username = ? OR lower(display_name) = ?) AND disabled = 0 ORDER BY username = ? DESC LIMIT 1",
    )
    .bind(&username)
    .bind(&username)
    .bind(&username)
    .fetch_optional(&state.db)
    .await?;
    let ok = match &row {
        Some((_, _, Some(hash), _)) => crate::auth::verify_secret_blocking(hash.clone(), pw).await,
        Some((_, _, None, Some(pin))) => crate::auth::verify_secret_blocking(pin.clone(), pw).await,
        _ => false,
    };
    let Some((id, name, _, _)) = row.filter(|_| ok) else {
        state.throttle.fail(&key);
        state.events.emit(EventInput::new("user.login_failed", Level::Warning, "jellyfin", format!("Jellyfin app sign-in failed for {username:?}"))).await;
        return Err(AppError::Unauthorized);
    };
    state.throttle.clear(&key);
    let token = crate::auth::new_token();
    let now = Utc::now();
    let device: String = format!("{} on {}", c.client, if c.device.is_empty() { "a device" } else { &c.device }).chars().take(80).collect();
    let session: i64 = sqlx::query_scalar("INSERT INTO sessions (token_hash, user_id, device, created_at, last_seen, expires_at) VALUES (?, ?, ?, ?, ?, ?) RETURNING id")
        .bind(crate::auth::hash_token(&token))
        .bind(id)
        .bind(&device)
        .bind(now.to_rfc3339())
        .bind(now.to_rfc3339())
        .bind((now + crate::auth::SESSION_LIFETIME).to_rfc3339())
        .fetch_one(&state.db)
        .await?;
    state.events.emit(EventInput::new("user.login", Level::Info, "jellyfin", format!("{name} signed in with {device}")).by(id)).await;
    Ok(Json(json!({
        "User": user_dto(&state, id).await?,
        "SessionInfo": session_dto(&state, id, &name, &c, session),
        "AccessToken": token,
        "ServerId": server_id(&state),
    })))
}

async fn logout(State(state): State<AppState>, jf: Jf) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM sessions WHERE id = ?").bind(jf.user.session_id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn me(State(state): State<AppState>, jf: Jf) -> AppResult<Json<Value>> {
    Ok(Json(user_dto(&state, jf.user.id).await?))
}

async fn user(State(state): State<AppState>, jf: Jf, axum::extract::Path(id): axum::extract::Path<String>) -> AppResult<Json<Value>> {
    match Jid::parse(&id) {
        Some(Jid::User(u)) if u == jf.user.id || jf.user.role == Role::Owner => Ok(Json(user_dto(&state, u).await?)),
        _ => Err(AppError::NotFound),
    }
}

async fn users(State(state): State<AppState>, jf: Jf) -> AppResult<Json<Value>> {
    Ok(Json(json!([user_dto(&state, jf.user.id).await?])))
}

async fn sessions(State(state): State<AppState>, jf: Jf) -> AppResult<Json<Value>> {
    let name: String = sqlx::query_scalar("SELECT display_name FROM users WHERE id = ?").bind(jf.user.id).fetch_one(&state.db).await?;
    Ok(Json(json!([session_dto(&state, jf.user.id, &name, &jf.client, jf.user.session_id)])))
}

async fn display_prefs(axum::extract::Path(id): axum::extract::Path<String>, p: Params) -> Json<Value> {
    Json(json!({
        "Id": id, "SortBy": "SortName", "RememberIndexing": false, "PrimaryImageHeight": 250, "PrimaryImageWidth": 250,
        "CustomPrefs": {}, "ScrollDirection": "Horizontal", "ShowBackdrop": true, "RememberSorting": false, "SortOrder": "Ascending",
        "ShowSidebar": false, "Client": p.get("client").unwrap_or("emby"),
    }))
}

/// Bytes for the app's network speed test.
async fn bitrate_test(p: Params) -> Response {
    let size = p.num("size").unwrap_or(500_000).clamp(1, 10_000_000) as usize;
    ([(header::CONTENT_TYPE, "application/octet-stream")], vec![0u8; size]).into_response()
}

/// The live connection apps keep open; Matinee only answers keep-alives.
async fn socket(ws: WebSocketUpgrade, State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> AppResult<Response> {
    let c = client_of(&headers, &uri);
    let token = c.token.ok_or(AppError::Unauthorized)?;
    crate::auth::session_user(&state, &token).await?;
    Ok(ws.on_upgrade(|mut sock: WebSocket| async move {
        let _ = sock.send(Message::Text(json!({ "MessageType": "ForceKeepAlive", "Data": 60 }).to_string().into())).await;
        while let Some(Ok(msg)) = sock.recv().await {
            if let Message::Text(t) = msg {
                if t.contains("KeepAlive") && sock.send(Message::Text(json!({ "MessageType": "KeepAlive" }).to_string().into())).await.is_err() {
                    break;
                }
            }
        }
    }))
}

/// Jellyfin's web client (the official iOS app loads it from the server).
async fn web_file(State(state): State<AppState>, req: Request) -> AppResult<Response> {
    let dir = std::path::PathBuf::from(state.settings.text("jellyfin.web_dir"));
    if !dir.join("index.html").exists() {
        return Err(bad("Jellyfin's web client isn't installed on this server."));
    }
    let rest = req.uri().path().strip_prefix("/web").unwrap_or("/").to_owned();
    let rest = if rest.is_empty() || rest == "/" { "/index.html".to_owned() } else { rest };
    let mut r = req;
    *r.uri_mut() = rest.parse().map_err(|_| AppError::NotFound)?;
    let res = tower_http::services::ServeDir::new(&dir).fallback(tower_http::services::ServeFile::new(dir.join("index.html"))).oneshot(r).await.map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(res.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        for id in [Jid::Title(42), Jid::Season(42, 0), Jid::Season(7, 2024), Jid::Episode(99999), Jid::View(2), Jid::User(1), Jid::File(5)] {
            let s = id.enc();
            assert_eq!(s.len(), 32);
            assert_eq!(Jid::parse(&s), Some(id));
            assert_eq!(Jid::parse(&dashed(&s)), Some(id));
        }
        assert_eq!(Jid::parse("zz"), None);
    }

    #[test]
    fn auth_header() {
        let a = parse_auth_header(r#"MediaBrowser Client="Jellyfin%20Web", Device="Firefox", DeviceId="abc", Version="10.11.0", Token="tok123""#);
        assert_eq!(a.get("client").map(String::as_str), Some("Jellyfin Web"));
        assert_eq!(a.get("token").map(String::as_str), Some("tok123"));
    }
}
