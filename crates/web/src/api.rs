//! Calls to the server's JSON API.

use gloo_net::http::{Request, Response};
use matinee_core::*;
use serde::{Serialize, de::DeserializeOwned};

#[derive(Debug, Clone)]
pub enum ApiError {
    /// Not signed in, or the session ended.
    Unauthorized,
    Message(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Unauthorized => write!(f, "Please sign in again."),
            ApiError::Message(m) => write!(f, "{m}"),
        }
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

thread_local! {
    /// The UI version the server named in its first reply since this page loaded.
    static UI_VERSION: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The server was upgraded while this page was open: load the new UI rather
/// than misread the new API. Returns true when a reload is under way.
fn reload_if_upgraded(resp: &Response) -> bool {
    let Some(version) = resp.headers().get("x-matinee-ui") else { return false };
    let upgraded = UI_VERSION.with(|v| {
        let mut v = v.borrow_mut();
        match v.as_deref() {
            None => {
                *v = Some(version);
                false
            }
            Some(old) => old != version,
        }
    });
    if upgraded && let Some(w) = web_sys::window() {
        let _ = w.location().reload();
    }
    upgraded
}

async fn check(resp: Result<Response, gloo_net::Error>) -> ApiResult<Response> {
    let resp = resp.map_err(|e| ApiError::Message(format!("Can't reach Matinee ({e}).")))?;
    if reload_if_upgraded(&resp) {
        return Err(ApiError::Message("Matinee was updated; reloading\u{2026}".into()));
    }
    match resp.status() {
        200..=299 => Ok(resp),
        401 => Err(ApiError::Unauthorized),
        429 => Err(ApiError::Message("Too many wrong tries. Wait a few minutes and try again.".into())),
        _ => {
            let text = resp.text().await.unwrap_or_default();
            Err(ApiError::Message(if text.is_empty() { format!("Error {}", resp.status()) } else { text }))
        }
    }
}

async fn json<T: DeserializeOwned>(resp: Response) -> ApiResult<T> {
    resp.json().await.map_err(|e| ApiError::Message(format!("Unexpected reply ({e}).")))
}

pub(crate) async fn get<T: DeserializeOwned>(url: &str) -> ApiResult<T> {
    json(check(Request::get(url).send().await).await?).await
}

async fn send<B: Serialize>(method: &str, url: &str, body: &B) -> ApiResult<Response> {
    let builder = match method {
        "PATCH" => Request::patch(url),
        "DELETE" => Request::delete(url),
        "PUT" => Request::put(url),
        _ => Request::post(url),
    };
    let req = builder.json(body).map_err(|e| ApiError::Message(e.to_string()))?;
    let resp = check(req.send().await).await?;
    // Requests / problems changed: the nav badge counts them again.
    if (url.starts_with("/api/requests") || url.starts_with("/api/issues") || url.starts_with("/api/blocklist"))
        && let Some(w) = web_sys::window()
        && let Ok(ev) = web_sys::Event::new("matinee-badges")
    {
        let _ = w.dispatch_event(&ev);
    }
    Ok(resp)
}

/// Mark watched / not watched (POST /api/watched).
pub(crate) async fn mark_watched(body: &serde_json::Value) -> ApiResult<()> {
    send("POST", "/api/watched", body).await.map(drop)
}

pub async fn setup_state() -> ApiResult<SetupState> {
    get("/api/setup").await
}

pub async fn setup(req: &SetupRequest) -> ApiResult<Me> {
    json(send("POST", "/api/setup", req).await?).await
}

pub async fn login(req: &LoginRequest) -> ApiResult<Me> {
    json(send("POST", "/api/login", req).await?).await
}

pub async fn logout() -> ApiResult<()> {
    send("POST", "/api/logout", &()).await.map(drop)
}

pub async fn me() -> ApiResult<Me> {
    get("/api/me").await
}

pub async fn update_me(update: &UserUpdate) -> ApiResult<Me> {
    json(send("PATCH", "/api/me", update).await?).await
}

pub async fn change_password(change: &PasswordChange) -> ApiResult<()> {
    send("POST", "/api/me/password", change).await.map(drop)
}

pub async fn set_private(on: bool) -> ApiResult<Me> {
    json(send("POST", "/api/me/private", &PrivateMode { on }).await?).await
}

pub async fn change_pin(pin: &str) -> ApiResult<()> {
    send("POST", "/api/me/pin", &PinChange { pin: pin.to_owned() }).await.map(drop)
}

pub async fn sessions() -> ApiResult<Vec<SessionRow>> {
    get("/api/me/sessions").await
}

pub async fn end_session(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/me/sessions/{id}"), &()).await.map(drop)
}

pub async fn profiles() -> ApiResult<Vec<Profile>> {
    get("/api/profiles").await
}

pub async fn switch(id: i64, secret: &str) -> ApiResult<Me> {
    json(send("POST", "/api/switch", &SwitchRequest { id, secret: secret.to_owned() }).await?).await
}

pub async fn users() -> ApiResult<Vec<UserRow>> {
    get("/api/users").await
}

pub async fn create_user(user: &NewUser) -> ApiResult<UserRow> {
    json(send("POST", "/api/users", user).await?).await
}

pub async fn update_user(id: i64, update: &UserUpdate) -> ApiResult<UserRow> {
    json(send("PATCH", &format!("/api/users/{id}"), update).await?).await
}

pub async fn my_history() -> ApiResult<Vec<PlayRecord>> {
    get("/api/me/history").await
}

pub async fn forget_play(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/me/history/{id}"), &()).await.map(drop)
}

pub async fn clear_history() -> ApiResult<()> {
    send("DELETE", "/api/me/history", &()).await.map(drop)
}

pub async fn delete_user(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/users/{id}"), &()).await.map(drop)
}

// System pages (owner only).

pub async fn settings() -> ApiResult<Vec<Setting>> {
    get("/api/settings").await
}

/// Try a TMDB or OMDb key before saving it; Ok is a message saying it works.
pub async fn check_key(service: &str, key: &str) -> ApiResult<String> {
    json(send("POST", "/api/keys/check", &serde_json::json!({ "service": service, "key": key })).await?).await
}

pub async fn update_settings(update: &SettingsUpdate) -> ApiResult<Vec<Setting>> {
    json(send("PATCH", "/api/settings", update).await?).await
}

pub async fn tags() -> ApiResult<Vec<Tag>> {
    get("/api/tags").await
}

pub async fn create_tag(input: &TagInput) -> ApiResult<Tag> {
    json(send("POST", "/api/tags", input).await?).await
}

pub async fn update_tag(id: i64, input: &TagInput) -> ApiResult<Tag> {
    json(send("PATCH", &format!("/api/tags/{id}"), input).await?).await
}

pub async fn delete_tag(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/tags/{id}"), &()).await.map(drop)
}

fn encode(s: &str) -> String {
    js_sys::encode_uri_component(s).as_string().unwrap_or_default()
}

pub async fn history(before: Option<i64>, level: &str, kind: &str, q: &str) -> ApiResult<HistoryPage> {
    let mut url = format!("/api/history?limit=100&level={}", encode(level));
    if let Some(b) = before {
        url.push_str(&format!("&before={b}"));
    }
    if !kind.is_empty() {
        url.push_str(&format!("&kind={}", encode(kind)));
    }
    if !q.is_empty() {
        url.push_str(&format!("&q={}", encode(q)));
    }
    get(&url).await
}

pub async fn tasks() -> ApiResult<Vec<TaskInfo>> {
    get("/api/tasks").await
}

pub async fn run_task(name: &str) -> ApiResult<()> {
    send("POST", &format!("/api/tasks/{name}/run"), &()).await.map(drop)
}

pub async fn cancel_task(name: &str) -> ApiResult<()> {
    send("POST", &format!("/api/tasks/{name}/cancel"), &()).await.map(drop)
}

pub async fn health() -> ApiResult<HealthReport> {
    get("/api/health").await
}

pub async fn backups() -> ApiResult<Vec<BackupFile>> {
    get("/api/backups").await
}

pub async fn backup_now() -> ApiResult<BackupFile> {
    json(send("POST", "/api/backups", &()).await?).await
}

pub async fn delete_backup(name: &str) -> ApiResult<()> {
    send("DELETE", &format!("/api/backups/{}", encode(name)), &()).await.map(drop)
}

pub async fn restore_backup(name: &str) -> ApiResult<()> {
    send("POST", &format!("/api/backups/{}/restore", encode(name)), &()).await.map(drop)
}

pub async fn upload_backup(file: web_sys::File) -> ApiResult<BackupFile> {
    let req = Request::post("/api/backups/upload")
        .header("content-type", "application/octet-stream")
        .body(file)
        .map_err(|e| ApiError::Message(e.to_string()))?;
    json(check(req.send().await).await?).await
}

pub async fn logs(level: &str, q: &str) -> ApiResult<Vec<LogLine>> {
    get(&format!("/api/logs?limit=1000&level={}&q={}", encode(level), encode(q))).await
}

pub async fn tokens() -> ApiResult<Vec<AccessToken>> {
    get("/api/me/tokens").await
}

pub async fn create_token(name: &str) -> ApiResult<CreatedToken> {
    json(send("POST", "/api/me/tokens", &NewAccessToken { name: name.to_owned() }).await?).await
}

pub async fn revoke_token(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/me/tokens/{id}"), &()).await.map(drop)
}

// ---------- Sources and indexers ----------

pub async fn sources(title_id: Option<i64>, episode_id: Option<i64>) -> ApiResult<SourcesReply> {
    let q = match (episode_id, title_id) {
        (Some(e), _) => format!("episode_id={e}"),
        (None, Some(t)) => format!("title_id={t}"),
        _ => String::new(),
    };
    get(&format!("/api/sources?{q}")).await
}

pub async fn download_links(links: Vec<String>) -> ApiResult<Vec<serde_json::Value>> {
    json(send("POST", "/api/downloads/add", &serde_json::json!({ "links": links, "route": "auto", "category": "" })).await?).await
}

pub async fn indexers() -> ApiResult<Vec<IndexerInfo>> {
    get("/api/indexers").await
}

pub async fn indexer_catalog() -> ApiResult<Vec<DefinitionInfo>> {
    get("/api/indexers/definitions").await
}

pub async fn save_indexer(id: Option<i64>, s: &IndexerSave) -> ApiResult<()> {
    match id {
        Some(id) => send("PUT", &format!("/api/indexers/{id}"), s).await.map(drop),
        None => send("POST", "/api/indexers", s).await.map(drop),
    }
}

pub async fn delete_indexer(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/indexers/{id}"), &()).await.map(drop)
}

pub async fn test_indexer(id: i64) -> ApiResult<String> {
    json(send("POST", &format!("/api/indexers/{id}/test"), &()).await?).await
}

pub async fn import_indexers(from: &str) -> ApiResult<String> {
    json(send("POST", &format!("/api/indexers/import?from={from}"), &()).await?).await
}

pub async fn sync_definitions() -> ApiResult<String> {
    json(send("POST", "/api/indexers/sync", &()).await?).await
}

pub async fn test_all_indexers() -> ApiResult<Vec<(i64, bool, String)>> {
    json(send("POST", "/api/indexers/test", &()).await?).await
}

pub async fn retry_indexer(id: i64) -> ApiResult<()> {
    send("POST", &format!("/api/indexers/{id}/retry"), &()).await.map(drop)
}

pub async fn indexer_stats(days: i64) -> ApiResult<Vec<IndexerStats>> {
    get(&format!("/api/indexers/stats?days={days}")).await
}

pub async fn indexer_history(indexer: Option<i64>, kind: &str, failed: bool, before: Option<i64>) -> ApiResult<Vec<QueryLog>> {
    let mut q = format!("kind={kind}&failed={failed}&limit=100");
    if let Some(i) = indexer {
        q.push_str(&format!("&indexer={i}"));
    }
    if let Some(b) = before {
        q.push_str(&format!("&before={b}"));
    }
    get(&format!("/api/indexers/history?{q}")).await
}

pub async fn feed_key() -> ApiResult<String> {
    get("/api/indexers/feed-key").await
}

pub async fn arrs_preview() -> ApiResult<Vec<ArrSwitch>> {
    get("/api/indexers/arrs").await
}

pub async fn arrs_switch(back: bool) -> ApiResult<Vec<ArrSwitch>> {
    json(send("POST", if back { "/api/indexers/arrs/switch-back" } else { "/api/indexers/arrs/switch" }, &()).await?).await
}

/// The Search page.
pub async fn manual_search(q: &str, kind: &str, cats: &str, indexers: &str) -> ApiResult<SourcesReply> {
    let enc = |s: &str| js_sys::encode_uri_component(s).as_string().unwrap_or_default();
    get(&format!("/api/search?q={}&kind={kind}&cats={cats}&indexers={indexers}", enc(q))).await
}

pub async fn grab(source: &SourceRef, route: &str) -> ApiResult<String> {
    json(send("POST", "/api/search/grab", &serde_json::json!({ "source": source, "route": route })).await?).await
}

// ---------- Family and requests ----------

pub async fn requests(scope: &str) -> ApiResult<Vec<MediaRequest>> {
    get(&format!("/api/requests?scope={scope}")).await
}

pub async fn create_request(r: &NewRequest) -> ApiResult<MediaRequest> {
    json(send("POST", "/api/requests", r).await?).await
}

pub async fn decide_request(id: i64, approve: bool, d: &Decision) -> ApiResult<MediaRequest> {
    json(send("POST", &format!("/api/requests/{id}/{}", if approve { "approve" } else { "deny" }), d).await?).await
}

pub async fn cancel_request(id: i64) -> ApiResult<()> {
    send("POST", &format!("/api/requests/{id}/cancel"), &()).await.map(drop)
}

pub async fn lookup(q: &str) -> ApiResult<Vec<LookupResult>> {
    get(&format!("/api/requests/lookup?q={}", js_sys::encode_uri_component(q))).await
}

pub async fn family_rules(uid: i64) -> ApiResult<FamilyRules> {
    get(&format!("/api/family/{uid}/rules")).await
}

pub async fn save_family_rules(uid: i64, r: &FamilyRules) -> ApiResult<FamilyRules> {
    json(send("PUT", &format!("/api/family/{uid}/rules"), r).await?).await
}

pub async fn grants(uid: i64) -> ApiResult<Vec<Grant>> {
    get(&format!("/api/family/{uid}/grants")).await
}

pub async fn remove_grant(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/family/grants/{id}"), &()).await.map(drop)
}

pub async fn activity(uid: i64) -> ApiResult<Vec<PlayRecord>> {
    get(&format!("/api/family/{uid}/activity")).await
}

pub async fn push_key() -> ApiResult<String> {
    get("/api/push/key").await
}

pub async fn push_subscribe(sub_json: &str) -> ApiResult<()> {
    let v: serde_json::Value = serde_json::from_str(sub_json).map_err(|e| ApiError::Message(e.to_string()))?;
    send("POST", "/api/push/subscribe", &v).await.map(drop)
}

pub async fn push_test() -> ApiResult<usize> {
    json(send("POST", "/api/push/test", &()).await?).await
}

// ---------- Discover, lists, issues ----------

pub async fn discover_rows(video: bool, released: bool) -> ApiResult<Vec<DiscoverRow>> {
    get(&format!("/api/discover?video={video}&released={released}")).await
}

pub async fn discover_row(key: &str, page: i64, genre: &str, video: bool, released: bool) -> ApiResult<Vec<DiscoverItem>> {
    get(&format!("/api/discover/row/{key}?page={page}&genre={}&video={video}&released={released}", js_sys::encode_uri_component(genre))).await
}

pub async fn discover_genres() -> ApiResult<Vec<String>> {
    get("/api/discover/genres").await
}

/// A Discover title's catalog id (put in the catalog unmonitored if needed).
pub async fn discover_open(body: &serde_json::Value) -> ApiResult<i64> {
    json(send("POST", "/api/discover/open", body).await?).await
}

pub async fn discover_search(q: &str) -> ApiResult<Vec<DiscoverItem>> {
    get(&format!("/api/discover/search?q={}", js_sys::encode_uri_component(q))).await
}

pub async fn watchlist_add(e: &ListEntry) -> ApiResult<ListEntry> {
    json(send("POST", "/api/watchlist", e).await?).await
}

pub async fn watchlist() -> ApiResult<Vec<ListEntry>> {
    get("/api/watchlist").await
}

pub async fn watchlist_remove(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/watchlist/{id}"), &()).await.map(drop)
}

pub async fn watchlist_remove_title(title_id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/watchlist/title/{title_id}"), &()).await.map(drop)
}

pub async fn blocklist() -> ApiResult<Vec<ListEntry>> {
    get("/api/blocklist").await
}

pub async fn block(e: &ListEntry) -> ApiResult<ListEntry> {
    json(send("POST", "/api/blocklist", e).await?).await
}

pub async fn unblock(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/blocklist/{id}"), &()).await.map(drop)
}

pub async fn issues(status: &str) -> ApiResult<Vec<Issue>> {
    get(&format!("/api/issues?status={status}")).await
}

pub async fn issue(id: i64) -> ApiResult<Issue> {
    get(&format!("/api/issues/{id}")).await
}

pub async fn report_issue(n: &NewIssue) -> ApiResult<Issue> {
    json(send("POST", "/api/issues", n).await?).await
}

pub async fn issue_comment(id: i64, body: &str) -> ApiResult<Issue> {
    json(send("POST", &format!("/api/issues/{id}/comments"), &serde_json::json!({ "body": body })).await?).await
}

pub async fn issue_status(id: i64, resolve: bool) -> ApiResult<Issue> {
    json(send("POST", &format!("/api/issues/{id}/{}", if resolve { "resolve" } else { "reopen" }), &()).await?).await
}

pub async fn quota() -> ApiResult<Quota> {
    get("/api/requests/quota").await
}

pub async fn badges() -> ApiResult<Badges> {
    get("/api/badges").await
}

pub async fn delete_request(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/requests/{id}"), &()).await.map(drop)
}

pub async fn retry_request(id: i64) -> ApiResult<MediaRequest> {
    json(send("POST", &format!("/api/requests/{id}/retry"), &()).await?).await
}

pub async fn import_seerr() -> ApiResult<String> {
    json(send("POST", "/api/requests/import-seerr", &()).await?).await
}

pub async fn notify_prefs() -> ApiResult<NotifyPrefs> {
    get("/api/notifications").await
}

pub async fn save_notify_prefs(p: &NotifyPrefs) -> ApiResult<()> {
    send("PUT", "/api/notifications", p).await.map(drop)
}

pub async fn push_devices() -> ApiResult<Vec<PushDevice>> {
    get("/api/push/devices").await
}

pub async fn remove_push_device(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/push/devices/{id}"), &()).await.map(drop)
}

// ---------- Quality ----------

pub async fn quality_setup() -> ApiResult<QualitySetup> {
    get("/api/quality").await
}

pub async fn save_qualities(list: &[QualityDef]) -> ApiResult<()> {
    send("PUT", "/api/quality/qualities", &list).await.map(drop)
}

pub async fn save_format(f: &CustomFormat) -> ApiResult<()> {
    if f.id > 0 { send("PUT", &format!("/api/quality/formats/{}", f.id), f).await.map(drop) } else { send("POST", "/api/quality/formats", f).await.map(drop) }
}

pub async fn delete_format(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/quality/formats/{id}"), &()).await.map(drop)
}

pub async fn import_formats(app: &str, json: &serde_json::Value) -> ApiResult<String> {
    self::json(send("POST", &format!("/api/quality/formats/import?app={app}"), json).await?).await
}

pub async fn save_profile(p: &QualityProfile) -> ApiResult<()> {
    if p.id > 0 { send("PUT", &format!("/api/quality/profiles/{}", p.id), p).await.map(drop) } else { send("POST", "/api/quality/profiles", p).await.map(drop) }
}

pub async fn delete_profile(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/quality/profiles/{id}"), &()).await.map(drop)
}

pub async fn save_release_profile(p: &ReleaseProfile) -> ApiResult<()> {
    if p.id > 0 { send("PUT", &format!("/api/quality/release-profiles/{}", p.id), p).await.map(drop) } else { send("POST", "/api/quality/release-profiles", p).await.map(drop) }
}

pub async fn delete_release_profile(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/quality/release-profiles/{id}"), &()).await.map(drop)
}

pub async fn try_release(t: &TryRelease) -> ApiResult<ReleaseDecision> {
    json(send("POST", "/api/quality/try", t).await?).await
}

// ---------- Acquisition ----------

pub async fn wanted(reason: &str, kind: &str) -> ApiResult<WantedReply> {
    get(&format!("/api/acquire/wanted?reason={reason}&kind={kind}")).await
}

pub async fn shadow(verdict: &str) -> ApiResult<Vec<ShadowDecision>> {
    get(&format!("/api/acquire/shadow?verdict={verdict}")).await
}

pub async fn shadow_summary() -> ApiResult<ShadowSummary> {
    get("/api/acquire/summary").await
}

pub async fn acquire_run(job: &str) -> ApiResult<String> {
    json(send("POST", &format!("/api/acquire/run/{job}"), &()).await?).await
}

pub async fn acquire_queue() -> ApiResult<Vec<QueueItem>> {
    get("/api/acquire/queue").await
}

pub async fn release_blocklist() -> ApiResult<Vec<BlocklistEntry>> {
    get("/api/acquire/blocklist").await
}

pub async fn release_unblock(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/acquire/blocklist/{id}"), &()).await.map(drop)
}

pub async fn naming_check() -> ApiResult<NamingCheck> {
    get("/api/acquire/naming-check").await
}

pub async fn title_acquire(id: i64) -> ApiResult<TitleAcquire> {
    get(&format!("/api/acquire/title/{id}")).await
}

pub async fn set_title_acquire(id: i64, update: &serde_json::Value) -> ApiResult<TitleAcquire> {
    json(send("PATCH", &format!("/api/acquire/title/{id}"), update).await?).await
}

pub async fn set_season_monitored(id: i64, season: i64, monitored: bool) -> ApiResult<TitleAcquire> {
    json(send("PATCH", &format!("/api/acquire/title/{id}/season/{season}"), &serde_json::json!({ "monitored": monitored })).await?).await
}

pub async fn search_title(id: i64) -> ApiResult<String> {
    json(send("POST", &format!("/api/acquire/title/{id}/search"), &()).await?).await
}

pub async fn cleanup() -> ApiResult<CleanupStatus> {
    get("/api/cleanup").await
}

pub async fn cleanup_run() -> ApiResult<String> {
    json(send("POST", "/api/cleanup/run", &()).await?).await
}

pub async fn cleanup_import_legacy() -> ApiResult<String> {
    json(send("POST", "/api/cleanup/import-legacy", &()).await?).await
}

pub async fn recycle_restore(id: i64) -> ApiResult<String> {
    json(send("POST", &format!("/api/cleanup/recycle/{id}/restore"), &()).await?).await
}

pub async fn recycle_purge(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/cleanup/recycle/{id}"), &()).await.map(drop)
}

pub async fn title_subtitles(title: i64) -> ApiResult<Vec<FileSubtitles>> {
    get(&format!("/api/subtitles/title/{title}")).await
}

pub async fn subtitle_search(file: i64) -> ApiResult<String> {
    json(send("POST", &format!("/api/subtitles/file/{file}/search"), &()).await?).await
}

pub async fn subtitle_offers(file: i64, lang: &str) -> ApiResult<Vec<SubtitleOffer>> {
    get(&format!("/api/subtitles/file/{file}/offers?lang={}", encode(lang))).await
}

pub async fn subtitle_download(file: i64, key: &str) -> ApiResult<String> {
    json(send("POST", &format!("/api/subtitles/file/{file}/download"), &serde_json::json!({ "key": key })).await?).await
}

pub async fn subtitle_extract(file: i64, track: i64) -> ApiResult<String> {
    json(send("POST", &format!("/api/subtitles/file/{file}/extract"), &serde_json::json!({ "track": track })).await?).await
}

pub async fn subtitle_shift(id: i64, ms: i64) -> ApiResult<String> {
    json(send("POST", &format!("/api/subtitles/saved/{id}/shift"), &serde_json::json!({ "ms": ms })).await?).await
}

pub async fn subtitle_sync(id: i64) -> ApiResult<String> {
    json(send("POST", &format!("/api/subtitles/saved/{id}/sync"), &()).await?).await
}

pub async fn subtitle_fix(id: i64, what: &str) -> ApiResult<String> {
    json(send("POST", &format!("/api/subtitles/saved/{id}/fix"), &serde_json::json!({ "what": what })).await?).await
}

pub async fn subtitle_delete(id: i64, blacklist: bool) -> ApiResult<String> {
    json(send("DELETE", &format!("/api/subtitles/saved/{id}?blacklist={blacklist}"), &()).await?).await
}

pub async fn subtitles_wanted() -> ApiResult<Vec<SubtitleWanted>> {
    get("/api/subtitles/wanted").await
}

pub async fn subtitle_blacklist() -> ApiResult<Vec<SubtitleBlacklisted>> {
    get("/api/subtitles/blacklist").await
}

pub async fn subtitle_unblacklist(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/subtitles/blacklist/{id}"), &()).await.map(drop)
}

pub async fn calendar(start: &str, end: &str, unmonitored: bool) -> ApiResult<Vec<CalendarEvent>> {
    get(&format!("/api/calendar?start={start}&end={end}&unmonitored={unmonitored}")).await
}

pub async fn calendar_feed() -> ApiResult<CalendarFeed> {
    get("/api/calendar/feed").await
}

pub async fn calendar_feed_new() -> ApiResult<CalendarFeed> {
    json(send("POST", "/api/calendar/feed", &()).await?).await
}

pub async fn calendar_feed_delete() -> ApiResult<()> {
    send("DELETE", "/api/calendar/feed", &()).await.map(drop)
}
