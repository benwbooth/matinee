//! One list of downloads (qBittorrent torrents and Premiumize transfers), one
//! way to add (cached on Premiumize → Premiumize, otherwise qBittorrent), one
//! speed control with download windows, and the free-space guard.

use std::collections::HashMap;
use crate::AppState;
use crate::auth::Owner;
use crate::debrid::{self, PAUSED, PROVIDER};
use crate::error::{AppError, AppResult, bad};
use crate::events::EventInput;
use crate::premiumize::magnet_hash;
use crate::qbit::{num, text};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{Datelike, Local, Timelike, Utc};
use matinee_core::Level;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeedMode {
    /// Follow the download windows.
    Auto,
    Full,
    Slow,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpeedState {
    pub mode: SpeedMode,
    /// What applies right now: full, slow or paused.
    pub effective: String,
    pub reason: String,
}

#[derive(Default)]
pub struct Control {
    mode: Option<SpeedMode>,
    effective: String,
    reason: String,
    /// Torrents the free-space guard stopped (to start again later).
    guard_stopped: HashSet<String>,
    pub guard: Option<String>,
}

#[derive(Clone, Default)]
pub struct Downloads {
    pub control: Arc<Mutex<Control>>,
}

/// A download in the merged list.
#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub id: String,
    pub source: String,
    pub name: String,
    pub state: String,
    /// dl, up, done, stalled, stopped, queued, checking, error, cloud
    pub class: String,
    pub progress: f64,
    pub size: f64,
    pub done: f64,
    pub speed: f64,
    pub eta: Option<i64>,
    pub category: String,
    pub added: String,
    pub error: Option<String>,
    pub path: String,
    /// The library title Matinee grabbed it for (matched by info hash), and its name.
    pub title_id: Option<i64>,
    pub title: Option<String>,
    /// The torrent's info hash (lower case), when known.
    #[serde(skip)]
    pub hash: Option<String>,
}

/// "Mon-Fri 01:00-07:00", "Sat,Sun 00:00-24:00", "Daily 02:00-06:30".
pub fn in_window(lines: &[String], weekday: u32, minute_of_day: u32) -> Option<bool> {
    let days = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let mut any = false;
    for line in lines {
        let mut parts = line.split_whitespace();
        let (Some(d), Some(t)) = (parts.next(), parts.next()) else { continue };
        let Some((from, to)) = t.split_once('-') else { continue };
        let hm = |s: &str| s.split_once(':').and_then(|(h, m)| Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?));
        let (Some(from), Some(to)) = (hm(from), hm(to)) else { continue };
        any = true;
        let d = d.to_lowercase();
        let day_ok = |wd: u32| {
            d == "daily" || d == "every" || d.split(',').any(|part| match part.split_once('-') {
                Some((a, b)) => match (days.iter().position(|x| a.starts_with(x)), days.iter().position(|x| b.starts_with(x))) {
                    (Some(a), Some(b)) => if a <= b { (a as u32..=b as u32).contains(&wd) } else { wd >= a as u32 || wd <= b as u32 },
                    _ => false,
                },
                None => days.iter().position(|x| part.starts_with(x)) == Some(wd as usize),
            })
        };
        let hit = if from <= to {
            day_ok(weekday) && minute_of_day >= from && minute_of_day < to
        } else {
            // Past midnight: the evening part belongs to the day it starts.
            (day_ok(weekday) && minute_of_day >= from) || (day_ok((weekday + 6) % 7) && minute_of_day < to)
        };
        if hit {
            return Some(true);
        }
    }
    any.then_some(false)
}

/// Work out and apply the speed (every minute, and when changed by hand).
pub async fn apply_speed(state: &AppState) -> anyhow::Result<String> {
    let windows = state.settings.list("downloads.windows");
    let now = Local::now();
    let in_win = in_window(&windows, now.weekday().num_days_from_monday(), now.hour() * 60 + now.minute());
    let (mode, guard) = {
        let c = state.downloads.control.lock().unwrap();
        (c.mode.unwrap_or(SpeedMode::Auto), c.guard.clone())
    };
    let outside = state.settings.text("downloads.outside_window");
    let (effective, reason) = match (mode, in_win) {
        _ if guard.is_some() => ("paused", guard.clone().unwrap()),
        (SpeedMode::Full, _) => ("full", "Set to full speed by hand".to_owned()),
        (SpeedMode::Slow, _) => ("slow", "Set to slow by hand".to_owned()),
        (SpeedMode::Auto, None) => ("full", "No download windows set".to_owned()),
        (SpeedMode::Auto, Some(true)) => ("full", "Inside a download window".to_owned()),
        (SpeedMode::Auto, Some(false)) => (if outside == "pause" { "paused" } else { "slow" }, "Outside the download windows".to_owned()),
    };
    // Premiumize downloads.
    let kib = |k: &str| state.settings.number(k).max(0) as u64 * 1024;
    state.debrid.set_limit(match effective {
        "paused" => PAUSED,
        "slow" => kib("downloads.debrid_slow_kib").max(1024),
        _ => kib("downloads.debrid_speed_kib"),
    });
    // qBittorrent: its alternative limits mean "slow". Leave it alone unless
    // Matinee has a reason (windows set, or a manual choice).
    let managed = in_win.is_some() || mode != SpeedMode::Auto;
    if managed && guard.is_none() && state.qbit.with_snapshot(|s| s.connected) {
        let want_alt = effective != "full";
        let is_alt = state.qbit.with_snapshot(|s| s.server_state.get("use_alt_speed_limits").and_then(Value::as_bool).unwrap_or(false));
        if want_alt != is_alt {
            state.qbit.post_form(state, "transfer/toggleSpeedLimitsMode", &[]).await?;
        }
    }
    let changed = {
        let mut c = state.downloads.control.lock().unwrap();
        let changed = c.effective != effective;
        c.effective = effective.to_owned();
        c.reason = reason.clone();
        changed
    };
    if changed {
        state
            .events
            .emit(EventInput::new("downloads.speed", Level::Info, "downloads", format!("Download speed: {effective} ({reason})")).data(json!({ "effective": effective })))
            .await;
    }
    Ok(format!("{effective}: {reason}"))
}

/// Stop downloading when the media drive is nearly full; carry on when there's room.
pub async fn guard_space(state: &AppState) -> anyhow::Result<String> {
    let path = state.settings.text("health.media_path");
    let Ok(st) = rustix::fs::statvfs(path.as_str()) else { return Ok("Media drive not readable; nothing to do".into()) };
    if !crate::health::is_mount_point(&path) {
        return Ok("Media drive not mounted; the health check reports it".into());
    }
    let pct = if st.f_blocks > 0 { st.f_bavail as f64 * 100.0 / st.f_blocks as f64 } else { 100.0 };
    let floor = state.settings.number("health.min_free_percent") as f64;
    let active = state.downloads.control.lock().unwrap().guard.is_some();
    if pct < floor && !active {
        // Stop torrents that are downloading (seeding ones don't use space).
        let hashes: Vec<String> = state.qbit.with_snapshot(|s| {
            s.torrents.iter().filter(|(_, t)| matches!(text(t, "state").as_str(), "downloading" | "forcedDL" | "stalledDL" | "metaDL" | "queuedDL")).map(|(h, _)| h.clone()).collect()
        });
        if !hashes.is_empty() {
            state.qbit.post_form(state, "torrents/stop", &[("hashes", &hashes.join("|"))]).await?;
        }
        let message = format!("Downloads paused: only {pct:.1}% free on the media drive (floor {floor:.0}%)");
        {
            let mut c = state.downloads.control.lock().unwrap();
            c.guard = Some(message.clone());
            c.guard_stopped = hashes.into_iter().collect();
        }
        state.events.emit(EventInput::new("downloads.space_low", Level::Error, "downloads", message.clone())).await;
        apply_speed(state).await?;
        return Ok(message);
    }
    if active && pct >= floor + 2.0 {
        let hashes: Vec<String> = {
            let mut c = state.downloads.control.lock().unwrap();
            c.guard = None;
            c.guard_stopped.drain().collect()
        };
        if !hashes.is_empty() {
            state.qbit.post_form(state, "torrents/start", &[("hashes", &hashes.join("|"))]).await?;
        }
        state
            .events
            .emit(EventInput::new("downloads.space_ok", Level::Info, "downloads", format!("Downloads resumed: {pct:.1}% free on the media drive")))
            .await;
        apply_speed(state).await?;
        return Ok("Space is back; downloads resumed".into());
    }
    Ok(format!("{pct:.1}% free"))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/downloads", get(list))
        .route("/api/downloads/add", post(add))
        .route("/api/downloads/speed", get(speed).post(set_speed))
        .route("/api/downloads/mine", get(mine))
        .route("/api/downloads/debrid/{id}/{action}", post(debrid_action))
        .route("/api/downloads/debrid/account", get(account))
}

#[derive(Serialize)]
struct Listing {
    items: Vec<Item>,
    speed: SpeedState,
    guard: Option<String>,
    premiumize: bool,
}

fn qbit_class(st: &str) -> (&'static str, &'static str) {
    match st {
        "downloading" | "forcedDL" => ("Downloading", "dl"),
        "metaDL" | "forcedMetaDL" => ("Getting metadata", "dl"),
        "stalledDL" => ("Stalled", "stalled"),
        "queuedDL" | "queuedUP" => ("Queued", "queued"),
        "pausedDL" | "stoppedDL" => ("Stopped", "stopped"),
        "uploading" | "forcedUP" | "stalledUP" => ("Seeding", "up"),
        "pausedUP" | "stoppedUP" => ("Completed", "done"),
        "checkingDL" | "checkingUP" | "checkingResumeData" | "allocating" | "moving" => ("Checking", "checking"),
        "error" | "missingFiles" => ("Error", "error"),
        _ => ("Unknown", "queued"),
    }
}

async fn list(State(state): State<AppState>, _owner: Owner) -> AppResult<Json<Listing>> {
    let mut items: Vec<Item> = state.qbit.with_snapshot(|s| {
        s.torrents
            .iter()
            .map(|(h, t)| {
                let (label, class) = qbit_class(&text(t, "state"));
                Item {
                    id: format!("qbit:{h}"),
                    source: "qbittorrent".into(),
                    name: text(t, "name"),
                    state: label.into(),
                    class: class.into(),
                    progress: num(t, "progress"),
                    size: num(t, "size"),
                    done: num(t, "completed"),
                    speed: num(t, "dlspeed"),
                    eta: (num(t, "progress") < 1.0 && num(t, "eta") < 8_640_000.0).then(|| num(t, "eta") as i64),
                    category: text(t, "category"),
                    added: chrono::DateTime::from_timestamp(num(t, "added_on") as i64, 0).map(|d| d.to_rfc3339()).unwrap_or_default(),
                    error: None,
                    // qBittorrent's own path, as it is on this machine (/downloads/… → /mnt/stuff/Downloads/…).
                    path: crate::library::import::map_path(&state, &text(t, "content_path")),
                    title_id: None,
                    title: None,
                    hash: Some(h.to_lowercase()),
                }
            })
            .collect()
    });
    // Cloud fetches made for streaming aren't downloads: they don't show here.
    for r in debrid::rows(&state, "").await?.into_iter().filter(|r| r.category != crate::torrent_stream::CATEGORY) {
        let live = state.debrid.progress(r.id);
        let done = live.map(|l| l.0 as f64).unwrap_or(r.done_bytes as f64);
        let speed = live.map(|l| l.1).unwrap_or(0.0);
        let total = r.total_bytes as f64;
        let (label, class, progress) = match r.state.as_str() {
            "cloud" => (format!("On Premiumize {:.0}%", r.cloud_progress * 100.0), "cloud", r.cloud_progress),
            "downloading" if r.paused => ("Paused".into(), "stopped", if total > 0.0 { done / total } else { 0.0 }),
            "downloading" => ("Downloading".into(), "dl", if total > 0.0 { done / total } else { 0.0 }),
            "completed" => ("Completed".into(), "done", 1.0),
            "in_cloud" => ("On Premiumize only".into(), "up", 1.0),
            _ => ("Failed".into(), "error", 0.0),
        };
        items.push(Item {
            id: format!("pm:{}", r.id),
            source: PROVIDER.into(),
            name: r.name,
            state: label,
            class: class.into(),
            progress,
            size: total,
            done,
            speed,
            eta: (speed > 0.0 && total > done).then(|| ((total - done) / speed) as i64),
            category: r.category,
            added: r.created_at,
            error: r.error,
            path: r.dest,
            title_id: None,
            title: None,
            hash: r.hash.map(|h| h.to_lowercase()),
        });
    }
    // Which title each one was grabbed for (the newest grab of that hash).
    let grabs: HashMap<String, (i64, String)> = sqlx::query_as::<_, (String, i64, String)>(
        "SELECT lower(d.hash), d.title_id, t.title FROM acquire_downloads d JOIN titles t ON t.id = d.title_id WHERE d.hash IS NOT NULL ORDER BY d.id",
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|(h, id, t)| (h, (id, t)))
    .collect();
    for it in &mut items {
        if let Some((id, t)) = it.hash.as_ref().and_then(|h| grabs.get(h)) {
            it.title_id = Some(*id);
            it.title = Some(t.clone());
        }
    }
    items.sort_by(|a, b| b.added.cmp(&a.added));
    let c = state.downloads.control.lock().unwrap();
    Ok(Json(Listing {
        items,
        speed: SpeedState { mode: c.mode.unwrap_or(SpeedMode::Auto), effective: c.effective.clone(), reason: c.reason.clone() },
        guard: c.guard.clone(),
        premiumize: !debrid::key(&state).is_empty(),
    }))
}

#[derive(Deserialize)]
struct AddRequest {
    links: Vec<String>,
    /// auto, qbittorrent or premiumize
    #[serde(default = "auto")]
    route: String,
    #[serde(default)]
    category: String,
    /// Premiumize only: keep it there for streaming, don't download.
    #[serde(default)]
    cloud_only: bool,
}

fn auto() -> String {
    "auto".into()
}

#[derive(Serialize)]
struct AddResult {
    link: String,
    route: String,
    ok: bool,
    message: String,
}

async fn add(State(state): State<AppState>, Owner(owner): Owner, Json(req): Json<AddRequest>) -> AppResult<Json<Vec<AddResult>>> {
    let links: Vec<String> = req.links.iter().map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect();
    if links.is_empty() {
        return Err(bad("Paste at least one magnet link or URL."));
    }
    let key = debrid::key(&state);
    let hashes: Vec<Option<String>> = links.iter().map(|l| magnet_hash(l)).collect();
    let cached: Vec<bool> = if req.route == "auto" && !key.is_empty() {
        let known: Vec<String> = hashes.iter().flatten().cloned().collect();
        let answers = state.debrid.api.cached(&key, &known).await.unwrap_or_else(|_| vec![false; known.len()]);
        let mut it = answers.into_iter();
        hashes.iter().map(|h| h.is_some() && it.next().unwrap_or(false)).collect()
    } else {
        vec![false; links.len()]
    };
    let mut out = Vec::new();
    for (i, link) in links.iter().enumerate() {
        let route = match req.route.as_str() {
            "premiumize" if !key.is_empty() => "premiumize",
            "qbittorrent" => "qbittorrent",
            "auto" if cached[i] => "premiumize",
            "premiumize" => return Err(bad("Set the Premiumize API key first (System › Settings).")),
            _ => "qbittorrent",
        };
        let result = if route == "premiumize" { add_debrid(&state, owner.id, link, hashes[i].clone(), &req.category, req.cloud_only, false).await } else { add_qbit(&state, link, &req.category).await };
        out.push(match result {
            Ok(message) => AddResult { link: link.clone(), route: route.into(), ok: true, message },
            Err(e) => AddResult { link: link.clone(), route: route.into(), ok: false, message: format!("{e:#}") },
        });
    }
    Ok(Json(out))
}

/// Which qBittorrent torrents are Matinee's: its categories (the media
/// categories clean-up knows, and streams) and every hash it grabbed or
/// linked to a library file. The torrent list shows only these by default.
async fn mine(State(state): State<AppState>, _owner: Owner) -> AppResult<Json<serde_json::Value>> {
    let mut categories: Vec<String> = Vec::new();
    for key in ["cleanup.categories_movies", "cleanup.categories_shows", "cleanup.categories_sports"] {
        categories.extend(state.settings.list(key));
    }
    categories.push(crate::torrent_stream::CATEGORY.to_owned());
    categories.sort();
    categories.dedup();
    let hashes: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT lower(hash) FROM (SELECT hash FROM acquire_downloads UNION SELECT hash FROM file_downloads UNION SELECT hash FROM debrid_downloads) WHERE hash IS NOT NULL AND hash <> ''",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({ "categories": categories, "hashes": hashes })))
}

pub(crate) async fn add_qbit(state: &AppState, link: &str, category: &str) -> anyhow::Result<String> {
    state.qbit.post_form(state, "torrents/add", &[("urls", link), ("category", category)]).await?;
    Ok("Added to qBittorrent".into())
}

fn display_name(link: &str) -> String {
    link.split(['?', '&'])
        .find_map(|p| p.strip_prefix("dn="))
        .map(|dn| serde_urlencoded::from_str::<Vec<(String, String)>>(&format!("x={dn}")).ok().and_then(|v| v.into_iter().next()).map(|(_, v)| v).unwrap_or_else(|| dn.to_owned()))
        .unwrap_or_else(|| link.rsplit('/').next().unwrap_or(link).chars().take(80).collect())
}

pub(crate) async fn add_debrid(state: &AppState, owner: i64, link: &str, hash: Option<String>, category: &str, cloud_only: bool, private: bool) -> anyhow::Result<String> {
    let key = debrid::key(state);
    let (transfer, name) = state.debrid.api.create(&key, link).await.map_err(|e| anyhow::anyhow!("{e}"))?;
    let name = if name.is_empty() { display_name(link) } else { name };
    let mut dest = std::path::PathBuf::from(state.settings.text("downloads.debrid_dir"));
    if !category.is_empty() {
        dest = dest.join(debrid::safe_rel(category));
    }
    dest = dest.join(debrid::safe_rel(&name));
    sqlx::query(
        "INSERT INTO debrid_downloads (provider, transfer_id, hash, name, src, category, dest, cloud_only, private, state, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'cloud', ?)",
    )
    .bind(PROVIDER)
    .bind(&transfer)
    .bind(&hash)
    .bind(&name)
    .bind(link)
    .bind(category)
    .bind(dest.to_string_lossy().as_ref())
    .bind(cloud_only)
    .bind(private)
    .bind(Utc::now().to_rfc3339())
    .execute(&state.db)
    .await?;
    // Incognito: nothing about it goes into the event log either.
    if !private {
    state
        .events
        .emit(EventInput::new("download.added", Level::Info, "downloads", format!("Added {name} to Premiumize")).by(owner).data(json!({ "source": PROVIDER, "hash": hash })))
        .await;
    }
    state.debrid.nudge();
    Ok("Added to Premiumize".into())
}

#[derive(Deserialize)]
struct ActionQuery {
    #[serde(default)]
    files: bool,
}

/// pause, resume, retry or delete one Premiumize download.
async fn debrid_action(
    State(state): State<AppState>,
    Owner(owner): Owner,
    Path((id, action)): Path<(i64, String)>,
    Query(q): Query<ActionQuery>,
) -> AppResult<StatusCode> {
    let row = debrid::rows(&state, &format!("WHERE id = {id}")).await?.into_iter().next().ok_or(AppError::NotFound)?;
    let key = debrid::key(&state);
    match action.as_str() {
        "pause" => {
            state.debrid.stop(id);
            sqlx::query("UPDATE debrid_downloads SET paused = 1 WHERE id = ?").bind(id).execute(&state.db).await?;
        }
        "resume" => {
            sqlx::query("UPDATE debrid_downloads SET paused = 0 WHERE id = ?").bind(id).execute(&state.db).await?;
        }
        "retry" => {
            let (transfer, _) = state.debrid.api.create(&key, &row.src).await.map_err(|e| bad(e.to_string()))?;
            sqlx::query("UPDATE debrid_downloads SET state = 'cloud', transfer_id = ?, error = NULL, attempts = attempts + 1, cleanup_at = NULL, cleaned = 0, paused = 0 WHERE id = ?")
                .bind(transfer)
                .bind(id)
                .execute(&state.db)
                .await?;
        }
        "download" if row.state == "in_cloud" => {
            sqlx::query("UPDATE debrid_downloads SET state = 'downloading', cloud_only = 0 WHERE id = ?").bind(id).execute(&state.db).await?;
        }
        "delete" => {
            state.debrid.stop(id);
            if !row.cleaned {
                if let Some(t) = &row.transfer_id {
                    let _ = state.debrid.api.delete_transfer(&key, t).await;
                }
                if let Some(f) = row.folder_id.as_deref().filter(|f| !f.is_empty()) {
                    let _ = state.debrid.api.delete_folder(&key, f).await;
                }
            }
            if q.files {
                let base = std::path::PathBuf::from(state.settings.text("downloads.debrid_dir"));
                let dest = std::path::PathBuf::from(&row.dest);
                // Only ever inside the debrid download folder.
                if dest.starts_with(&base) && dest != base {
                    let _ = tokio::fs::remove_dir_all(&dest).await;
                }
            }
            sqlx::query("DELETE FROM debrid_downloads WHERE id = ?").bind(id).execute(&state.db).await?;
            state
                .events
                .emit(EventInput::new("download.removed", Level::Info, "downloads", format!("Removed {}{}", row.name, if q.files { " and its files" } else { "" })).by(owner.id))
                .await;
        }
        _ => return Err(AppError::NotFound),
    }
    state.debrid.nudge();
    Ok(StatusCode::NO_CONTENT)
}

async fn speed(State(state): State<AppState>, _owner: Owner) -> Json<SpeedState> {
    let c = state.downloads.control.lock().unwrap();
    Json(SpeedState { mode: c.mode.unwrap_or(SpeedMode::Auto), effective: c.effective.clone(), reason: c.reason.clone() })
}

#[derive(Deserialize)]
struct SetSpeed {
    mode: SpeedMode,
}

async fn set_speed(State(state): State<AppState>, _owner: Owner, Json(req): Json<SetSpeed>) -> AppResult<Json<SpeedState>> {
    state.downloads.control.lock().unwrap().mode = Some(req.mode);
    apply_speed(&state).await.map_err(|e| bad(format!("{e:#}")))?;
    let c = state.downloads.control.lock().unwrap();
    Ok(Json(SpeedState { mode: c.mode.unwrap_or(SpeedMode::Auto), effective: c.effective.clone(), reason: c.reason.clone() }))
}

async fn account(State(state): State<AppState>, _owner: Owner) -> AppResult<Json<Value>> {
    let key = debrid::key(&state);
    if key.is_empty() {
        return Ok(Json(json!({ "configured": false })));
    }
    match state.debrid.api.account(&key).await {
        Ok(a) => Ok(Json(json!({ "configured": true, "premium_until": a.premium_until, "limit_used": a.limit_used, "space_used": a.space_used }))),
        Err(e) => Ok(Json(json!({ "configured": true, "error": e.to_string() }))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn download_windows() {
        let night = w(&["Mon-Fri 01:00-07:00", "Sat,Sun 00:00-24:00"]);
        assert_eq!(in_window(&night, 0, 2 * 60), Some(true)); // Monday 02:00
        assert_eq!(in_window(&night, 0, 8 * 60), Some(false)); // Monday 08:00
        assert_eq!(in_window(&night, 5, 15 * 60), Some(true)); // Saturday afternoon
        assert_eq!(in_window(&[], 0, 0), None);
        // Across midnight: Friday 23:00 to 06:00 belongs to Friday.
        let late = w(&["Fri 23:00-06:00"]);
        assert_eq!(in_window(&late, 4, 23 * 60 + 30), Some(true));
        assert_eq!(in_window(&late, 5, 3 * 60), Some(true)); // Saturday 03:00
        assert_eq!(in_window(&late, 6, 3 * 60), Some(false)); // Sunday 03:00
        assert_eq!(in_window(&w(&["Daily 02:00-03:00"]), 3, 150), Some(true));
    }

    #[test]
    fn names_from_magnets() {
        assert_eq!(display_name("magnet:?xt=urn:btih:aa&dn=Some.Show.S01E01"), "Some.Show.S01E01");
        assert_eq!(display_name("magnet:?xt=urn:btih:aa&dn=A%20B"), "A B");
    }
}
