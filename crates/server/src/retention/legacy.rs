//! What the old apps knew that clean-up needs: which download each library
//! file came from (Sonarr/Radarr import history, Sportarr's grabs, RDTClient's
//! folders) and their "keep" tags. Read from copies of their databases, which
//! are mounted read-only; nothing is ever written to them.

use crate::AppState;
use crate::library::import::map_path;
use chrono::Utc;
use serde_json::{Value, json};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use sqlx::Row;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct Link {
    pub hash: String,
    pub client: String,
    pub category: String,
    pub content_path: Option<String>,
    pub added_at: Option<String>,
    /// The release name it was downloaded as.
    pub release: String,
}

/// Opens a copy of an app's database (with its write-ahead log, so the newest
/// rows are there too). None when the app's folder isn't mounted.
pub(crate) async fn open_copy(state: &AppState, db: &Path) -> anyhow::Result<Option<(SqlitePool, tempfile::TempDir)>> {
    if !db.is_file() {
        return Ok(None);
    }
    let tmp = tempfile::Builder::new().prefix("legacy-").tempdir_in(&state.config.data_dir)?;
    let name = db.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let copy = tmp.path().join(&name);
    tokio::fs::copy(db, &copy).await?;
    for ext in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{ext}", db.display()));
        if side.is_file() {
            tokio::fs::copy(&side, tmp.path().join(format!("{name}{ext}"))).await?;
        }
    }
    let opts = SqliteConnectOptions::new().filename(&copy);
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await?;
    Ok(Some((pool, tmp)))
}

fn debrid_client(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("rdtclient") || n.contains("premiumize") || n.contains("alldebrid") || n.contains("debrid")
}

/// RDTClient's downloads by hash: category, folder on the drive, when added.
async fn rdtclient(state: &AppState, dir: &Path) -> anyhow::Result<HashMap<String, Link>> {
    let mut out = HashMap::new();
    for provider in ["premiumize", "alldebrid"] {
        let Some((db, _tmp)) = open_copy(state, &dir.join("rdtclient").join(provider).join("rdtclient.db")).await? else { continue };
        let rows = sqlx::query("SELECT Hash, Category, RdName, Added FROM Torrents").fetch_all(&db).await?;
        for r in rows {
            let hash: String = r.get::<Option<String>, _>("Hash").unwrap_or_default().to_lowercase();
            let cat: String = r.get::<Option<String>, _>("Category").unwrap_or_default();
            let name: Option<String> = r.get("RdName");
            if hash.is_empty() {
                continue;
            }
            let content = name.filter(|n| !n.is_empty()).map(|n| map_path(state, &format!("/data/Downloads/debrid-{provider}/{cat}/{n}")));
            out.insert(hash.clone(), Link { hash, client: "rdtclient".into(), category: cat, content_path: content, added_at: r.get("Added"), release: String::new() });
        }
        db.close().await;
    }
    Ok(out)
}

/// The folder (or file) a debrid download dropped, from the file's path in it:
/// ".../debrid-premiumize/sonarr/<download>/<file>" → ".../sonarr/<download>".
fn dropped_root(state: &AppState, dropped: &str) -> Option<String> {
    let parts: Vec<&str> = dropped.split('/').collect();
    let i = parts.iter().position(|p| p.starts_with("debrid-"))?;
    (parts.len() > i + 2).then(|| map_path(state, &parts[..i + 3].join("/")))
}

fn link_for(state: &AppState, rdt: &HashMap<String, Link>, hash: &str, client_name: &str, category: &str, dropped: Option<&str>) -> Link {
    let hash = hash.to_lowercase();
    if debrid_client(client_name) {
        // Known to RDTClient: its folder and date. Otherwise the folder from the
        // imported file's path, and no date (which keeps it until RDTClient's is known).
        return rdt.get(&hash).cloned().unwrap_or_else(|| Link {
            hash: hash.clone(),
            client: "rdtclient".into(),
            category: category.into(),
            content_path: dropped.and_then(|d| dropped_root(state, d)),
            added_at: None,
            release: String::new(),
        });
    }
    Link { hash, client: "qbittorrent".into(), category: category.into(), content_path: None, added_at: None, release: String::new() }
}

/// Sonarr or Radarr: the newest import of each library path.
async fn arr_history(state: &AppState, db: &SqlitePool, category: &str, rdt: &HashMap<String, Link>) -> anyhow::Result<HashMap<String, Link>> {
    let rows = sqlx::query("SELECT DownloadId, Data, COALESCE(SourceTitle, '') AS SourceTitle FROM History WHERE EventType = 3 AND DownloadId IS NOT NULL AND DownloadId != '' ORDER BY Date, Id").fetch_all(db).await?;
    let mut out = HashMap::new();
    for r in rows {
        let data: Value = serde_json::from_str(&r.get::<String, _>("Data")).unwrap_or(Value::Null);
        let Some(imported) = data.get("importedPath").and_then(Value::as_str).filter(|p| !p.is_empty()) else { continue };
        let client = data.get("downloadClientName").and_then(Value::as_str).unwrap_or_default();
        let mut link = link_for(state, rdt, &r.get::<String, _>("DownloadId"), client, category, data.get("droppedPath").and_then(Value::as_str));
        link.release = r.get("SourceTitle");
        out.insert(map_path(state, imported), link);
    }
    Ok(out)
}

/// Sportarr: each import, joined to the newest grab of that event before it.
async fn sportarr_history(state: &AppState, db: &SqlitePool, rdt: &HashMap<String, Link>) -> anyhow::Result<HashMap<String, Link>> {
    let clients: HashMap<i64, String> = sqlx::query_as("SELECT Id, Name FROM DownloadClients").fetch_all(db).await?.into_iter().collect();
    let grabs = sqlx::query("SELECT EventId, COALESCE(PartName, '') AS PartName, COALESCE(Title, '') AS Title, DownloadId, GrabbedAt, DownloadClientId FROM GrabHistory WHERE WasImported = 1 AND DownloadId IS NOT NULL AND DownloadId != '' ORDER BY GrabbedAt")
        .fetch_all(db)
        .await?;
    let imports = sqlx::query("SELECT EventId, DestinationPath, COALESCE(Part, '') AS Part, ImportedAt FROM ImportHistories ORDER BY ImportedAt").fetch_all(db).await?;
    let mut out = HashMap::new();
    for i in imports {
        let (event, at, part): (i64, String, String) = (i.get("EventId"), i.get("ImportedAt"), i.get("Part"));
        let grab = grabs
            .iter()
            .filter(|g| g.get::<i64, _>("EventId") == event && g.get::<String, _>("GrabbedAt") <= at)
            .filter(|g| part.is_empty() || g.get::<String, _>("PartName").is_empty() || g.get::<String, _>("PartName") == part)
            .next_back();
        let Some(g) = grab else { continue };
        let client = g.get::<Option<i64>, _>("DownloadClientId").and_then(|id| clients.get(&id)).cloned().unwrap_or_default();
        let mut link = link_for(state, rdt, &g.get::<String, _>("DownloadId"), &client, "sportarr", None);
        link.release = g.get("Title");
        out.insert(map_path(state, &i.get::<String, _>("DestinationPath")), link);
    }
    Ok(out)
}

/// Titles carrying the app's "keep" tag, as Matinee title ids.
async fn keep_tagged(state: &AppState, db: &SqlitePool, app: &str, table: &str) -> anyhow::Result<Vec<i64>> {
    let tags: Vec<(i64, String)> = sqlx::query_as("SELECT Id, Label FROM Tags").fetch_all(db).await?;
    let keep: HashSet<i64> = tags.into_iter().filter(|(_, l)| l.eq_ignore_ascii_case("keep")).map(|(id, _)| id).collect();
    if keep.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(i64, Option<String>)> = sqlx::query_as(&format!("SELECT Id, Tags FROM {table}")).fetch_all(db).await?;
    let mut out = Vec::new();
    for (id, tags) in rows {
        let ids: Vec<i64> = serde_json::from_str(tags.as_deref().unwrap_or("[]")).unwrap_or_default();
        if ids.iter().any(|t| keep.contains(t)) {
            let title: Option<i64> = sqlx::query_scalar("SELECT title_id FROM external_ids WHERE kind = ? AND value = ?").bind(app).bind(id.to_string()).fetch_optional(&state.db).await?;
            out.extend(title);
        }
    }
    Ok(out)
}

/// Reads all of it into Matinee. Safe to run again: Matinee's own links win,
/// and Keep is only ever switched on here.
pub async fn import(state: &AppState) -> anyhow::Result<String> {
    let dir = PathBuf::from(state.settings.text("cleanup.legacy_dir"));
    let rdt = rdtclient(state, &dir).await?;
    let mut links: Vec<(String, Link, &str)> = Vec::new();
    let mut keep: Vec<i64> = Vec::new();
    let mut apps = Vec::new();
    for (app, category, table) in [("sonarr", "sonarr", "Series"), ("radarr", "radarr", "Movies"), ("sportarr", "sportarr", "Leagues")] {
        let Some((db, _tmp)) = open_copy(state, &dir.join(app).join(format!("{app}.db"))).await? else { continue };
        let found = if app == "sportarr" { sportarr_history(state, &db, &rdt).await? } else { arr_history(state, &db, category, &rdt).await? };
        links.extend(found.into_iter().map(|(p, l)| (p, l, app)));
        keep.extend(keep_tagged(state, &db, app, table).await?);
        db.close().await;
        apps.push(app);
    }
    if apps.is_empty() {
        return Ok(format!("No old app databases under {}", dir.display()));
    }
    let present: HashSet<String> = sqlx::query_scalar("SELECT path FROM media_files WHERE present = 1").fetch_all(&state.db).await?.into_iter().collect();
    let ours: HashSet<String> = sqlx::query_scalar("SELECT DISTINCT path FROM file_downloads WHERE source = 'matinee'").fetch_all(&state.db).await?.into_iter().collect();
    let now = Utc::now().to_rfc3339();
    let mut tx = state.db.begin().await?;
    let mut n = 0;
    for (path, l, app) in &links {
        if !present.contains(path) || ours.contains(path) {
            continue;
        }
        sqlx::query("DELETE FROM file_downloads WHERE path = ? AND source != 'matinee'").bind(path).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO file_downloads (path, hash, client, category, content_path, added_at, source, at, release) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(path)
            .bind(&l.hash)
            .bind(&l.client)
            .bind(&l.category)
            .bind(&l.content_path)
            .bind(&l.added_at)
            .bind(app)
            .bind(&now)
            .bind(&l.release)
            .execute(&mut *tx)
            .await?;
        n += 1;
    }
    for t in &keep {
        sqlx::query("UPDATE titles SET keep = 1 WHERE id = ?").bind(t).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    let msg = format!(
        "Read {}: {n} of {} library files linked to their downloads, {} titles kept",
        apps.join(", "),
        present.len(),
        keep.len()
    );
    state
        .events
        .emit(crate::events::EventInput::new("cleanup.legacy", matinee_core::Level::Info, "cleanup", msg.clone()).data(json!({ "links": n, "keep": keep.len() })))
        .await;
    Ok(msg)
}
