//! Downloading through Premiumize: Matinee creates the transfer, follows it
//! until Premiumize has the files, downloads them to the media drive (with
//! resume, parallel downloads and speed limits), and removes the cloud copy
//! afterwards. Only transfers Matinee created are ever touched.

use crate::AppState;
use crate::events::EventInput;
use crate::premiumize::{PmError, Premiumize, RemoteFile, Transfer};
use chrono::{DateTime, TimeDelta, Utc};
use matinee_core::Level;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::Notify;

pub const PROVIDER: &str = "premiumize";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Row {
    pub id: i64,
    pub provider: String,
    pub transfer_id: Option<String>,
    pub folder_id: Option<String>,
    pub file_id: Option<String>,
    pub hash: Option<String>,
    pub name: String,
    pub src: String,
    pub category: String,
    pub dest: String,
    pub cloud_only: bool,
    pub state: String,
    pub paused: bool,
    pub cloud_progress: f64,
    pub done_bytes: i64,
    pub total_bytes: i64,
    pub files: String,
    pub error: Option<String>,
    pub attempts: i64,
    pub created_at: String,
    pub cloud_done_at: Option<String>,
    pub completed_at: Option<String>,
    pub cleanup_at: Option<String>,
    pub cleaned: bool,
}

/// Bytes per second the downloader may use; 0 = unlimited, `PAUSED` = stop.
pub const PAUSED: u64 = u64::MAX;

#[derive(Default)]
struct Live {
    /// Download id → (bytes so far, speed sampler).
    progress: HashMap<i64, (u64, f64, Instant, u64)>,
    running: HashMap<i64, tokio::task::AbortHandle>,
}

#[derive(Clone)]
pub struct Debrid {
    pub api: Premiumize,
    wake: Arc<Notify>,
    live: Arc<Mutex<Live>>,
    /// Current speed limit (bytes/s), shared by every running download.
    limit: Arc<Mutex<u64>>,
    /// Account info cache for health checks.
    pub account: Arc<Mutex<Option<(Instant, Result<crate::premiumize::Account, String>)>>>,
}

impl Debrid {
    pub fn new(base: &str) -> Debrid {
        Debrid {
            api: Premiumize::new(base),
            wake: Arc::default(),
            live: Arc::default(),
            limit: Arc::new(Mutex::new(0)),
            account: Arc::default(),
        }
    }

    pub fn nudge(&self) {
        self.wake.notify_one();
    }

    pub fn set_limit(&self, bytes_per_sec: u64) {
        *self.limit.lock().unwrap() = bytes_per_sec;
        if bytes_per_sec == PAUSED {
            for (_, h) in self.live.lock().unwrap().running.drain() {
                h.abort();
            }
        } else {
            self.nudge();
        }
    }

    pub fn limit(&self) -> u64 {
        *self.limit.lock().unwrap()
    }

    /// Bytes downloaded so far and current speed, for rows being downloaded.
    pub fn progress(&self, id: i64) -> Option<(u64, f64)> {
        self.live.lock().unwrap().progress.get(&id).map(|(b, s, _, _)| (*b, *s))
    }

    pub fn stop(&self, id: i64) {
        if let Some(h) = self.live.lock().unwrap().running.remove(&id) {
            h.abort();
        }
    }

    pub fn start(state: AppState) {
        tokio::spawn(async move {
            loop {
                if let Err(e) = tick(&state).await {
                    tracing::debug!("debrid: {e:#}");
                }
                let every = std::env::var("MATINEE_DEBRID_TICK_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000);
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(every)) => {}
                    _ = state.debrid.wake.notified() => {}
                }
            }
        });
    }
}

pub fn key(state: &AppState) -> String {
    state.settings.text("premiumize.api_key")
}

pub async fn rows(state: &AppState, filter: &str) -> anyhow::Result<Vec<Row>> {
    Ok(sqlx::query_as::<_, Row>(&format!("SELECT * FROM debrid_downloads {filter} ORDER BY id DESC")).fetch_all(&state.db).await?)
}

/// Keep only safe path parts: no "..", no empty parts, no leading slash.
pub fn safe_rel(path: &str) -> PathBuf {
    path.split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
        .map(|p| p.replace('\0', ""))
        .collect()
}

fn filter_files(state: &AppState, files: Vec<RemoteFile>) -> (Vec<RemoteFile>, Vec<String>) {
    let re = regex::Regex::new(&state.settings.text("downloads.exclude_regex")).ok();
    let min = state.settings.number("downloads.min_file_mb").max(0) as u64 * 1_000_000;
    let mut skipped = Vec::new();
    let kept = files
        .into_iter()
        .filter(|f| {
            let bad = re.as_ref().is_some_and(|r| r.is_match(&f.path)) || f.size < min;
            if bad {
                skipped.push(f.path.clone());
            }
            !bad
        })
        .collect();
    (kept, skipped)
}

async fn set(state: &AppState, id: i64, sql: &str, binds: Vec<serde_json::Value>) -> anyhow::Result<()> {
    let mut q = sqlx::query(sql);
    for b in binds {
        q = match b {
            serde_json::Value::Null => q.bind(None::<String>),
            serde_json::Value::Bool(v) => q.bind(v),
            serde_json::Value::Number(n) if n.is_i64() => q.bind(n.as_i64()),
            serde_json::Value::Number(n) => q.bind(n.as_f64()),
            serde_json::Value::String(s) => q.bind(s),
            other => q.bind(other.to_string()),
        };
    }
    q.bind(id).execute(&state.db).await?;
    Ok(())
}

async fn fail(state: &AppState, row: &Row, message: String) -> anyhow::Result<()> {
    set(state, row.id, "UPDATE debrid_downloads SET state = 'failed', error = ?, cleanup_at = ? WHERE id = ?", vec![json!(message), json!(Utc::now().to_rfc3339())]).await?;
    state
        .events
        .emit(
            EventInput::new("download.failed", Level::Warning, "downloads", format!("{}: {message}", row.name))
                .data(json!({ "source": PROVIDER, "id": row.id, "hash": row.hash })),
        )
        .await;
    Ok(())
}

async fn tick(state: &AppState) -> anyhow::Result<()> {
    let key = key(state);
    if key.is_empty() {
        return Ok(());
    }
    let api = &state.debrid.api;
    let active = rows(state, "WHERE state IN ('cloud', 'downloading') OR (cleaned = 0 AND cleanup_at IS NOT NULL)").await?;
    if active.is_empty() {
        return Ok(());
    }
    let transfers: HashMap<String, Transfer> = match api.transfers(&key).await {
        Ok(list) => list.into_iter().map(|t| (t.id.clone(), t)).collect(),
        Err(PmError::RateLimited) => return Ok(()),
        Err(e) => anyhow::bail!("{e}"),
    };
    let lifetime = TimeDelta::hours(state.settings.number("downloads.debrid_lifetime_hours").max(1));
    for row in &active {
        match row.state.as_str() {
            "cloud" => follow_cloud(state, &key, row, transfers.get(row.transfer_id.as_deref().unwrap_or("")), lifetime).await?,
            "downloading" if !row.paused => ensure_download(state, row.clone()),
            _ => {}
        }
        // Remove the provider's copy once it's due.
        if !row.cleaned && row.cleanup_at.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).is_some_and(|t| t.with_timezone(&Utc) <= Utc::now()) {
            remove_cloud_copy(state, &key, row).await;
        }
    }
    Ok(())
}

async fn follow_cloud(state: &AppState, key: &str, row: &Row, t: Option<&Transfer>, lifetime: TimeDelta) -> anyhow::Result<()> {
    let Some(t) = t else {
        return fail(state, row, "the transfer disappeared from Premiumize".into()).await;
    };
    let age = DateTime::parse_from_rfc3339(&row.created_at).map(|c| Utc::now() - c.with_timezone(&Utc)).unwrap_or_default();
    match t.status.as_str() {
        "finished" | "seeding" => {
            let files = state.debrid.api.files(key, t).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            let (kept, skipped) = filter_files(state, files);
            if kept.is_empty() {
                return fail(state, row, if skipped.is_empty() { "Premiumize has no files for it".into() } else { format!("nothing left after the file filter (skipped {})", skipped.join(", ")) }).await;
            }
            let total: u64 = kept.iter().map(|f| f.size).sum();
            let next = if row.cloud_only { "in_cloud" } else { "downloading" };
            set(
                state,
                row.id,
                "UPDATE debrid_downloads SET state = ?, cloud_progress = 1, files = ?, total_bytes = ?, folder_id = ?, file_id = ?, cloud_done_at = ? WHERE id = ?",
                vec![json!(next), json!(serde_json::to_string(&kept)?), json!(total as i64), json!(t.folder_id), json!(t.file_id), json!(Utc::now().to_rfc3339())],
            )
            .await?;
            if !skipped.is_empty() {
                state
                    .events
                    .emit(EventInput::new("download.filtered", Level::Info, "downloads", format!("{}: skipped {}", row.name, skipped.join(", "))).data(json!({ "id": row.id })))
                    .await;
            }
            state.debrid.nudge();
        }
        "error" | "deleted" | "banned" | "timeout" => {
            let why = t.message.clone().unwrap_or_else(|| t.status.clone());
            let max = state.settings.number("downloads.debrid_retries").max(0);
            if row.attempts <= max {
                let _ = state.debrid.api.delete_transfer(key, &t.id).await;
                match state.debrid.api.create(key, &row.src).await {
                    Ok((id, _)) => {
                        set(state, row.id, "UPDATE debrid_downloads SET transfer_id = ?, attempts = attempts + 1, error = ? WHERE id = ?", vec![json!(id), json!(format!("retrying after: {why}"))]).await?;
                    }
                    Err(e) => fail(state, row, format!("{why}; retry failed: {e}")).await?,
                }
            } else {
                let _ = state.debrid.api.delete_transfer(key, &t.id).await;
                fail(state, row, format!("Premiumize: {why}")).await?;
            }
        }
        _ if age > lifetime => {
            let _ = state.debrid.api.delete_transfer(key, &t.id).await;
            fail(state, row, format!("Premiumize didn't finish it within {} hours", lifetime.num_hours())).await?;
        }
        _ => {
            let progress = t.progress.unwrap_or(0.0).clamp(0.0, 1.0);
            let msg = t.message.clone().filter(|m| !m.is_empty());
            set(state, row.id, "UPDATE debrid_downloads SET cloud_progress = ?, error = ? WHERE id = ?", vec![json!(progress), json!(msg)]).await?;
        }
    }
    Ok(())
}

/// Removes Matinee's download `id` from the provider too, if it's still there.
pub async fn forget(state: &AppState, key: &str, id: i64) {
    if let Ok(rows) = rows(state, &format!("WHERE id = {id}")).await
        && let Some(row) = rows.into_iter().next()
        && !row.cleaned
    {
        remove_cloud_copy(state, key, &row).await;
    }
}

/// Incognito: removes the cloud transfers an Incognito stream started for
/// this release, from Premiumize and from Matinee's own list, leaving no trace.
pub async fn forget_private(state: &AppState, key: &str, link: &str, hash: &str) {
    let rows: Vec<(i64,)> = sqlx::query_as("SELECT id FROM debrid_downloads WHERE private = 1 AND (src = ? OR (? <> '' AND lower(hash) = ?))")
        .bind(link)
        .bind(hash)
        .bind(hash)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    for (id,) in rows {
        drop_private(state, key, id).await;
    }
}

async fn drop_private(state: &AppState, key: &str, id: i64) {
    drop_row(state, key, id, true).await
}

/// Removes a transfer from Premiumize (its cloud copy too) and from Matinee.
async fn drop_row(state: &AppState, key: &str, id: i64, private_only: bool) {
    if let Ok(rows) = rows(state, &format!("WHERE id = {id}")).await
        && let Some(row) = rows.into_iter().next()
    {
        let api = &state.debrid.api;
        if let Some(t) = &row.transfer_id {
            let _ = api.delete_transfer(key, t).await;
        }
        if let Some(f) = row.folder_id.as_deref().filter(|f| !f.is_empty()) {
            let _ = api.delete_folder(key, f).await;
        } else if let Some(f) = row.file_id.as_deref().filter(|f| !f.is_empty()) {
            let _ = api.delete_item(key, f).await;
        }
    }
    let sql = if private_only { "DELETE FROM debrid_downloads WHERE id = ? AND private = 1" } else { "DELETE FROM debrid_downloads WHERE id = ?" };
    let _ = sqlx::query(sql).bind(id).execute(&state.db).await;
}

/// Cloud fetches made for streaming: one stuck at nothing for half an hour
/// (no seeders) is given up, and a finished one leaves the cloud after a day
/// (Premiumize's cache keeps the release, so streaming it again is instant).
pub async fn sweep_streams(state: &AppState) -> String {
    let key = key(state);
    if key.is_empty() {
        return String::new();
    }
    let now = chrono::Utc::now();
    let stuck = (now - chrono::Duration::minutes(30)).to_rfc3339();
    let old = (now - chrono::Duration::hours(24)).to_rfc3339();
    let ids: Vec<(i64,)> = sqlx::query_as(
        "SELECT id FROM debrid_downloads WHERE category = ? AND ((state = 'cloud' AND cloud_progress <= 0 AND created_at < ?) OR created_at < ?)",
    )
    .bind(crate::torrent_stream::CATEGORY)
    .bind(&stuck)
    .bind(&old)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    for (id,) in &ids {
        drop_row(state, &key, *id, false).await;
    }
    if ids.is_empty() { String::new() } else { format!("; removed {} stream fetch(es) from Premiumize", ids.len()) }
}

/// Incognito transfers nobody went on to play: removed after a day.
pub async fn sweep_private(state: &AppState) -> String {
    let key = key(state);
    if key.is_empty() {
        return String::new();
    }
    let cutoff = (chrono::Utc::now() - chrono::Duration::hours(24)).to_rfc3339();
    let ids: Vec<(i64,)> = sqlx::query_as("SELECT id FROM debrid_downloads WHERE private = 1 AND created_at < ?").bind(cutoff).fetch_all(&state.db).await.unwrap_or_default();
    for (id,) in &ids {
        drop_private(state, &key, *id).await;
    }
    if ids.is_empty() { String::new() } else { format!("; removed {} Incognito transfer(s) from Premiumize", ids.len()) }
}

async fn remove_cloud_copy(state: &AppState, key: &str, row: &Row) {
    let api = &state.debrid.api;
    if let Some(t) = &row.transfer_id {
        let _ = api.delete_transfer(key, t).await;
    }
    if let Some(f) = row.folder_id.as_deref().filter(|f| !f.is_empty()) {
        let _ = api.delete_folder(key, f).await;
    } else if let Some(f) = row.file_id.as_deref().filter(|f| !f.is_empty()) {
        let _ = api.delete_item(key, f).await;
    }
    let _ = sqlx::query("UPDATE debrid_downloads SET cleaned = 1 WHERE id = ?").bind(row.id).execute(&state.db).await;
    if row.state == "completed" {
        state
            .events
            .emit(EventInput::new("download.cloud_removed", Level::Info, "downloads", format!("Removed {} from Premiumize", row.name)).data(json!({ "id": row.id })))
            .await;
    }
}

/// Start downloading a row if a slot is free and it isn't already running.
fn ensure_download(state: &AppState, row: Row) {
    let debrid = &state.debrid;
    if debrid.limit() == PAUSED {
        return;
    }
    let parallel = state.settings.number("downloads.debrid_parallel").max(1) as usize;
    let mut live = debrid.live.lock().unwrap();
    live.running.retain(|_, h| !h.is_finished());
    if live.running.contains_key(&row.id) || live.running.len() >= parallel {
        return;
    }
    let st = state.clone();
    let id = row.id;
    let handle = tokio::spawn(async move {
        let result = download(&st, &row).await;
        st.debrid.live.lock().unwrap().progress.remove(&row.id);
        match result {
            Ok(()) => {
                let delay = st.settings.number("downloads.debrid_cleanup_minutes").max(0);
                let now = Utc::now();
                let _ = set(
                    &st,
                    row.id,
                    "UPDATE debrid_downloads SET state = 'completed', done_bytes = total_bytes, error = NULL, completed_at = ?, cleanup_at = ? WHERE id = ?",
                    vec![json!(now.to_rfc3339()), json!((now + TimeDelta::minutes(delay)).to_rfc3339())],
                )
                .await;
                st.events
                    .emit(
                        EventInput::new("download.completed", Level::Info, "downloads", format!("Finished downloading {} from Premiumize", row.name))
                            .data(json!({ "source": PROVIDER, "id": row.id, "hash": row.hash, "path": row.dest, "size": row.total_bytes })),
                    )
                    .await;
            }
            Err(e) => {
                let _ = fail(&st, &row, format!("{e:#}")).await;
            }
        }
        st.debrid.nudge();
    });
    live.running.insert(id, handle.abort_handle());
}

async fn download(state: &AppState, row: &Row) -> anyhow::Result<()> {
    let files: Vec<RemoteFile> = serde_json::from_str(&row.files)?;
    let base = PathBuf::from(&row.dest);
    let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).read_timeout(Duration::from_secs(60)).build()?;
    let mut done_before: u64 = 0;
    for file in &files {
        let path = base.join(safe_rel(&file.path));
        if !path.starts_with(&base) {
            anyhow::bail!("unsafe file name {}", file.path);
        }
        if tokio::fs::metadata(&path).await.is_ok_and(|m| m.len() == file.size) {
            done_before += file.size;
            continue;
        }
        if let Some(dir) = path.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        let mut attempt = 0;
        loop {
            match fetch(state, row.id, &client, file, &path, done_before).await {
                Ok(()) => break,
                Err(e) if attempt < 3 => {
                    attempt += 1;
                    tracing::warn!("{}: {e:#}; retrying", file.path);
                    tokio::time::sleep(Duration::from_secs(5 * attempt)).await;
                }
                Err(e) => return Err(e.context(format!("downloading {}", file.path))),
            }
        }
        done_before += file.size;
        let _ = sqlx::query("UPDATE debrid_downloads SET done_bytes = ? WHERE id = ?").bind(done_before as i64).bind(row.id).execute(&state.db).await;
    }
    Ok(())
}

/// One file, resuming a `.part` file, at the shared speed limit.
async fn fetch(state: &AppState, id: i64, client: &reqwest::Client, file: &RemoteFile, path: &Path, before: u64) -> anyhow::Result<()> {
    let part = path.with_extension(format!("{}part", path.extension().map(|e| format!("{}.", e.to_string_lossy())).unwrap_or_default()));
    let have = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
    let mut req = client.get(&file.link);
    if have > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={have}-"));
    }
    let mut res = req.send().await?.error_for_status()?;
    let resumed = res.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    let mut out = tokio::fs::OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(&part).await?;
    let mut got = if resumed { have } else { 0 };
    let mut window_start = Instant::now();
    let mut window_bytes: u64 = 0;
    let mut last_save = Instant::now();
    while let Some(chunk) = res.chunk().await? {
        out.write_all(&chunk).await?;
        got += chunk.len() as u64;
        window_bytes += chunk.len() as u64;
        // Speed limit: sleep off whatever this second went over.
        let limit = state.debrid.limit();
        if limit != 0 && limit != PAUSED {
            let should = Duration::from_secs_f64(window_bytes as f64 / limit as f64);
            let elapsed = window_start.elapsed();
            if should > elapsed {
                tokio::time::sleep(should - elapsed).await;
            }
        }
        if window_start.elapsed() > Duration::from_secs(2) {
            let speed = window_bytes as f64 / window_start.elapsed().as_secs_f64();
            state.debrid.live.lock().unwrap().progress.insert(id, (before + got, speed, Instant::now(), 0));
            window_start = Instant::now();
            window_bytes = 0;
        }
        if last_save.elapsed() > Duration::from_secs(5) {
            let _ = sqlx::query("UPDATE debrid_downloads SET done_bytes = ? WHERE id = ?").bind((before + got) as i64).bind(id).execute(&state.db).await;
            last_save = Instant::now();
        }
    }
    out.flush().await?;
    drop(out);
    if file.size > 0 && got != file.size {
        anyhow::bail!("got {got} of {} bytes", file.size);
    }
    tokio::fs::rename(&part, path).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_paths_stay_inside() {
        assert_eq!(safe_rel("../../etc/passwd"), PathBuf::from("etc/passwd"));
        assert_eq!(safe_rel("/Show/./S01E01.mkv"), PathBuf::from("Show/S01E01.mkv"));
        assert_eq!(safe_rel("a\\..\\b"), PathBuf::from("a/b"));
    }
}
