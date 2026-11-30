//! Backups of Matinee's database (accounts, settings, history; never media).
//! Scheduled copies are pruned to the configured count; manual, uploaded and
//! before-restore copies stay until deleted. Restoring happens at the next
//! start: the server records which backup to restore, exits, Docker starts it
//! again, and it swaps the file in before opening the database.

use crate::AppState;
use crate::auth::Owner;
use crate::error::{AppError, AppResult, bad};
use crate::events::EventInput;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDateTime, Utc};
use matinee_core::{BackupFile, Level};
use serde_json::json;
use std::path::{Path, PathBuf};

const KINDS: [&str; 4] = ["scheduled", "manual", "uploaded", "before-restore"];
const RESTORE_MARKER: &str = "restore-pending";

pub fn dir(state: &AppState) -> PathBuf {
    state.config.data_dir.join("backups")
}

/// `matinee-<kind>-<YYYYmmdd-HHMMSS>.db` → (kind, time).
fn parse_name(name: &str) -> Option<(&'static str, DateTime<Utc>)> {
    let rest = name.strip_prefix("matinee-")?.strip_suffix(".db")?;
    let kind = KINDS.into_iter().find(|k| rest.starts_with(&format!("{k}-")))?;
    let stamp = &rest[kind.len() + 1..];
    let t = NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S").ok()?;
    Some((kind, t.and_utc()))
}

fn list_dir(dir: &Path) -> Vec<BackupFile> {
    let mut files: Vec<BackupFile> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let (kind, at) = parse_name(&name)?;
            Some(BackupFile {
                size_bytes: e.metadata().ok()?.len(),
                created_at: at.to_rfc3339(),
                kind: kind.into(),
                name,
            })
        })
        .collect();
    files.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    files
}

pub fn newest(state: &AppState) -> Option<DateTime<Utc>> {
    list_dir(&dir(state))
        .into_iter()
        .filter(|b| b.kind != "uploaded")
        .filter_map(|b| DateTime::parse_from_rfc3339(&b.created_at).ok())
        .map(|t| t.with_timezone(&Utc))
        .max()
}

/// Copy the live database into a new backup file (SQLite's `VACUUM INTO`
/// makes a consistent, compact copy while the server keeps running).
pub async fn create(state: &AppState, kind: &str) -> anyhow::Result<BackupFile> {
    let dir = dir(state);
    tokio::fs::create_dir_all(&dir).await?;
    let mut now = Utc::now();
    let mut path;
    loop {
        path = dir.join(format!("matinee-{kind}-{}.db", now.format("%Y%m%d-%H%M%S")));
        if !path.exists() {
            break;
        }
        now += chrono::TimeDelta::seconds(1);
    }
    sqlx::query("VACUUM INTO ?").bind(path.to_string_lossy().as_ref()).execute(&state.db).await?;
    let size = tokio::fs::metadata(&path).await?.len();
    Ok(BackupFile {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        size_bytes: size,
        created_at: now.to_rfc3339(),
        kind: kind.into(),
    })
}

/// The scheduled task: back up, then keep only the newest scheduled copies.
pub async fn scheduled(state: &AppState) -> anyhow::Result<String> {
    let made = create(state, "scheduled").await?;
    let keep = state.settings.number("backup.keep").max(1) as usize;
    let mut removed = 0;
    for old in list_dir(&dir(state)).into_iter().filter(|b| b.kind == "scheduled").skip(keep) {
        if tokio::fs::remove_file(dir(state).join(&old.name)).await.is_ok() {
            removed += 1;
        }
    }
    Ok(format!(
        "Saved {} ({}){}",
        made.name,
        crate::health::human_bytes(made.size_bytes),
        if removed > 0 { format!(", removed {removed} old") } else { String::new() }
    ))
}

/// Checks a file is a Matinee database that can be restored.
async fn validate(path: &Path) -> anyhow::Result<()> {
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{ConnectOptions, Connection};
    let mut conn = SqliteConnectOptions::new().filename(path).read_only(true).connect().await?;
    let check: String = sqlx::query_scalar("PRAGMA integrity_check").fetch_one(&mut conn).await?;
    if check != "ok" {
        anyhow::bail!("the file is damaged ({check})");
    }
    let owners: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role = 'owner' AND disabled = 0")
        .fetch_one(&mut conn)
        .await
        .map_err(|_| anyhow::anyhow!("it isn't a Matinee backup"))?;
    if owners == 0 {
        anyhow::bail!("it has no owner account that can sign in");
    }
    conn.close().await?;
    Ok(())
}

/// At startup, before the database is opened: if a restore was asked for,
/// keep the current database as a before-restore backup and put the chosen
/// one in its place.
pub fn apply_pending_restore(data_dir: &Path, db_file: &Path) -> anyhow::Result<()> {
    let marker = data_dir.join(RESTORE_MARKER);
    let Ok(name) = std::fs::read_to_string(&marker) else { return Ok(()) };
    let name = name.trim();
    let source = data_dir.join("backups").join(name);
    if parse_name(name).is_none() || !source.is_file() {
        std::fs::remove_file(&marker)?;
        anyhow::bail!("restore of {name} skipped: the backup is gone");
    }
    if db_file.exists() {
        let keep = data_dir
            .join("backups")
            .join(format!("matinee-before-restore-{}.db", Utc::now().format("%Y%m%d-%H%M%S")));
        std::fs::copy(db_file, &keep)?;
    }
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db_file.display()));
    }
    std::fs::copy(&source, db_file)?;
    std::fs::remove_file(&marker)?;
    tracing::warn!("restored the database from {name}");
    Ok(())
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/backups", get(list).post(backup_now))
        .route(
            "/api/backups/upload",
            post(upload).layer(DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        .route("/api/backups/{name}", delete(remove).get(download))
        .route("/api/backups/{name}/restore", post(restore))
}

fn checked_name(name: &str) -> AppResult<&str> {
    // Only names this module makes, so nothing outside the folder is reachable.
    parse_name(name).map(|_| name).ok_or(AppError::NotFound)
}

async fn list(State(state): State<AppState>, _owner: Owner) -> Json<Vec<BackupFile>> {
    Json(list_dir(&dir(&state)))
}

async fn backup_now(State(state): State<AppState>, Owner(owner): Owner) -> AppResult<Json<BackupFile>> {
    let made = create(&state, "manual").await?;
    state
        .events
        .emit(EventInput::new("backup.created", Level::Info, "backups", format!("Backed up to {}", made.name)).by(owner.id))
        .await;
    Ok(Json(made))
}

async fn download(State(state): State<AppState>, _owner: Owner, UrlPath(name): UrlPath<String>) -> AppResult<Response> {
    let name = checked_name(&name)?;
    let bytes = tokio::fs::read(dir(&state).join(name)).await.map_err(|_| AppError::NotFound)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/vnd.sqlite3".to_owned()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        ],
        bytes,
    )
        .into_response())
}

async fn remove(State(state): State<AppState>, Owner(owner): Owner, UrlPath(name): UrlPath<String>) -> AppResult<StatusCode> {
    let name = checked_name(&name)?;
    tokio::fs::remove_file(dir(&state).join(name)).await.map_err(|_| AppError::NotFound)?;
    state
        .events
        .emit(EventInput::new("backup.deleted", Level::Info, "backups", format!("Deleted backup {name}")).by(owner.id))
        .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn upload(State(state): State<AppState>, Owner(owner): Owner, body: Bytes) -> AppResult<Json<BackupFile>> {
    let dir = dir(&state);
    tokio::fs::create_dir_all(&dir).await?;
    let name = format!("matinee-uploaded-{}.db", Utc::now().format("%Y%m%d-%H%M%S"));
    let path = dir.join(&name);
    tokio::fs::write(&path, &body).await?;
    if let Err(e) = validate(&path).await {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(bad(format!("Can't use that file: {e}.")));
    }
    state
        .events
        .emit(EventInput::new("backup.uploaded", Level::Info, "backups", format!("Uploaded backup {name}")).by(owner.id))
        .await;
    Ok(Json(BackupFile {
        name,
        size_bytes: body.len() as u64,
        created_at: Utc::now().to_rfc3339(),
        kind: "uploaded".into(),
    }))
}

/// Checks the backup, records it for the next start, and restarts.
async fn restore(State(state): State<AppState>, Owner(owner): Owner, UrlPath(name): UrlPath<String>) -> AppResult<StatusCode> {
    let name = checked_name(&name)?.to_owned();
    validate(&dir(&state).join(&name)).await.map_err(|e| bad(format!("Can't restore it: {e}.")))?;
    tokio::fs::write(state.config.data_dir.join(RESTORE_MARKER), &name).await?;
    state
        .events
        .emit(
            EventInput::new("backup.restoring", Level::Warning, "backups", format!("Restoring {name}; Matinee restarts"))
                .by(owner.id)
                .data(json!({ "backup": name })),
        )
        .await;
    // Give the reply time to leave, then exit; Docker starts the server again
    // and it restores before opening the database.
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        std::process::exit(0);
    });
    Ok(StatusCode::ACCEPTED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        let (kind, at) = parse_name("matinee-before-restore-20261130-101500.db").unwrap();
        assert_eq!(kind, "before-restore");
        assert_eq!(at.to_rfc3339(), "2026-11-30T10:15:00+00:00");
        assert!(parse_name("matinee-scheduled-2026.db").is_none());
        assert!(parse_name("../etc/passwd").is_none());
        assert!(parse_name("matinee-other-20261130-101500.db").is_none());
    }
}
