//! Clean-up: the janitor's retention rules, exactly, in the one place that
//! deletes (phase 8). Watched files go once they and their download are old
//! enough and a real torrent has seeded enough; when the drive is nearly full,
//! TV and sports files go one at a time (watched first, oldest first) until
//! there's room. Movies never go for space, Keep titles never go at all.
//!
//! It fails closed: if anything it needs can't be read (the drive, Jellyfin's
//! watched marks, qBittorrent), the pass stops and nothing is deleted. A file
//! with no record of its download stays. A download goes only once no library
//! file needs it, and its data stays while another download shares it.

pub mod legacy;

use crate::AppState;
use crate::auth::Owner;
use crate::error::{AppError, AppResult};
use crate::events::EventInput;
use axum::extract::{Path as UrlPath, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, TimeDelta, Utc};
use matinee_core::{CleanupAction, CleanupFile, CleanupItem, CleanupReport, CleanupStatus, Level, RecycledFile};
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Default)]
pub struct Rules {
    pub enabled: bool,
    pub movies: bool,
    pub shows: bool,
    pub sports: bool,
    pub require_ended: bool,
    pub min_age_days: i64,
    pub min_ratio: f64,
    pub emergency: bool,
    pub emergency_unwatched: bool,
    pub min_free_percent: i64,
    /// The download categories Matinee looks after, per kind. A download in any
    /// other category (ROMs, something added by hand) is never touched.
    pub movie_categories: Vec<String>,
    pub show_categories: Vec<String>,
    pub sports_categories: Vec<String>,
}

impl Rules {
    pub fn categories(&self, kind: &str) -> &[String] {
        match kind {
            "movie" => &self.movie_categories,
            "sports" => &self.sports_categories,
            _ => &self.show_categories,
        }
    }

    pub fn allows(&self, kind: &str, category: &str) -> bool {
        self.categories(kind).iter().any(|c| c.eq_ignore_ascii_case(category))
    }

    pub fn from(state: &AppState) -> Rules {
        let s = &state.settings;
        Rules {
            enabled: s.bool("cleanup.enabled"),
            movies: s.bool("cleanup.movies"),
            shows: s.bool("cleanup.shows"),
            sports: s.bool("cleanup.sports"),
            require_ended: s.bool("cleanup.require_ended"),
            min_age_days: s.number("cleanup.min_age_days"),
            min_ratio: s.text("cleanup.min_ratio").trim().parse().unwrap_or(2.0),
            emergency: s.bool("cleanup.emergency"),
            emergency_unwatched: s.bool("cleanup.emergency_unwatched"),
            min_free_percent: s.number("cleanup.min_free_percent"),
            movie_categories: s.list("cleanup.categories_movies"),
            show_categories: s.list("cleanup.categories_shows"),
            sports_categories: s.list("cleanup.categories_sports"),
        }
    }
}

/// One library file and what's known about it.
#[derive(Debug, Clone, Default)]
pub struct FileInfo {
    pub id: i64,
    pub title_id: i64,
    pub kind: String,
    pub title: String,
    pub title_status: String,
    pub keep: bool,
    pub delete_after_days: i64,
    pub path: String,
    pub size: i64,
    pub added_at: String,
    pub episode_ids: Vec<i64>,
    pub label: String,
    pub part: Option<String>,
    pub air_date: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Torrent {
    pub hash: String,
    pub category: String,
    pub ratio: f64,
    pub added_on: i64,
    pub content_path: String,
}

#[derive(Debug, Clone, Default)]
pub struct DebridRow {
    pub id: i64,
    pub category: String,
    pub dest: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct Inputs {
    pub now: DateTime<Utc>,
    pub files: Vec<FileInfo>,
    /// Path → (watched, last played).
    pub watched: HashMap<String, (bool, Option<String>)>,
    pub playing_paths: HashSet<String>,
    pub playing_titles: HashSet<i64>,
    pub playing_episodes: HashSet<i64>,
    pub links: HashMap<String, Vec<legacy::Link>>,
    /// None: qBittorrent isn't set up.
    pub torrents: Option<HashMap<String, Torrent>>,
    pub debrid: HashMap<String, DebridRow>,
    pub watcher: String,
}

fn parse_time(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|t| t.with_timezone(&Utc))
        .or_else(|| chrono::NaiveDateTime::parse_from_str(s.get(..19)?, "%Y-%m-%d %H:%M:%S").ok().map(|t| t.and_utc()))
        .or_else(|| chrono::NaiveDateTime::parse_from_str(s.get(..19)?, "%Y-%m-%dT%H:%M:%S").ok().map(|t| t.and_utc()))
}

fn days(n: i64) -> String {
    if n == 1 { "1 day".into() } else { format!("{n} days") }
}

/// Why the download behind a file isn't ready to go (empty: it is).
fn download_reasons(inp: &Inputs, rules: &Rules, f: &FileInfo) -> Vec<String> {
    let Some(links) = inp.links.get(&f.path).filter(|l| !l.is_empty()) else {
        return vec!["No record of which download it came from".into()];
    };
    let min_age = TimeDelta::days(rules.min_age_days);
    let mut out = Vec::new();
    for l in links {
        let (category, added, ratio) = match l.client.as_str() {
            "qbittorrent" => {
                let Some(torrents) = &inp.torrents else {
                    out.push("qBittorrent isn't set up in Matinee".into());
                    continue;
                };
                let Some(t) = torrents.get(&l.hash) else {
                    out.push("Its torrent is no longer in qBittorrent".into());
                    continue;
                };
                let added = (t.added_on > 0).then(|| DateTime::from_timestamp(t.added_on, 0)).flatten();
                (t.category.clone(), added, Some(t.ratio))
            }
            "premiumize" => {
                let Some(d) = inp.debrid.get(&l.hash) else {
                    out.push("Its Premiumize download is no longer in Matinee".into());
                    continue;
                };
                (d.category.clone(), parse_time(&d.created_at), None)
            }
            _ => {
                if l.content_path.is_none() || l.added_at.is_none() {
                    out.push("RDTClient no longer lists its download".into());
                    continue;
                }
                (l.category.clone(), l.added_at.as_deref().and_then(parse_time), None)
            }
        };
        if !rules.allows(&f.kind, &category) {
            out.push(format!("Its download is in the category \"{category}\", which Matinee doesn't look after"));
        }
        match added {
            None => out.push("Unknown when its download started".into()),
            Some(a) if inp.now - a < min_age => out.push(format!("Its download started {} ago (needs {})", days((inp.now - a).num_days()), days(rules.min_age_days))),
            _ => {}
        }
        if let Some(r) = ratio
            && r + 1e-9 < rules.min_ratio
        {
            out.push(format!("Seed ratio {r:.2} (needs {:.1})", rules.min_ratio));
        }
    }
    out
}

fn playing(inp: &Inputs, f: &FileInfo) -> bool {
    inp.playing_paths.contains(&f.path) || inp.playing_titles.contains(&f.title_id) || f.episode_ids.iter().any(|e| inp.playing_episodes.contains(e))
}

fn kind_on(rules: &Rules, kind: &str) -> bool {
    match kind {
        "movie" => rules.movies,
        "sports" => rules.sports,
        _ => rules.shows,
    }
}

/// Past a sports title's "delete after N days".
fn league_expired(inp: &Inputs, f: &FileInfo) -> bool {
    f.kind == "sports"
        && f.delete_after_days > 0
        && f.air_date.as_deref().and_then(|d| chrono::NaiveDate::parse_from_str(d.get(..10)?, "%Y-%m-%d").ok()).is_some_and(|d| (inp.now.date_naive() - d).num_days() >= f.delete_after_days)
}

/// Every file with its verdict, the normal queue, and the low-space order.
pub fn plan(inp: &Inputs, rules: &Rules) -> (Vec<CleanupFile>, Vec<CleanupItem>, Vec<CleanupItem>) {
    let mut files = Vec::new();
    let mut queue = Vec::new();
    let min_age = TimeDelta::days(rules.min_age_days);
    for f in &inp.files {
        let (watched, last) = inp.watched.get(&f.path).cloned().unwrap_or((false, None));
        let league = league_expired(inp, f);
        let mut reasons = Vec::new();
        if !rules.enabled {
            reasons.push("Clean-up of watched files is off".into());
        } else if !kind_on(rules, &f.kind) {
            reasons.push(format!("Clean-up of {} is off", match f.kind.as_str() { "movie" => "movies", "sports" => "sports", _ => "shows" }));
        }
        if f.keep {
            reasons.push("Keep is on for this title".into());
        }
        if playing(inp, f) {
            reasons.push("Playing right now".into());
        }
        if !watched && !league {
            reasons.push(if inp.watcher.is_empty() { "Not watched yet".into() } else { format!("Not watched yet by {}", inp.watcher) });
        }
        if f.kind == "series" && f.episode_ids.is_empty() {
            reasons.push("Not matched to an episode".into());
        }
        if rules.require_ended && f.kind == "series" && !f.title_status.eq_ignore_ascii_case("ended") {
            reasons.push("The show hasn't ended (only ended shows are cleaned up)".into());
        }
        if !league {
            match parse_time(&f.added_at) {
                None => reasons.push("Unknown when it arrived".into()),
                Some(a) if inp.now - a < min_age => reasons.push(format!("Arrived {} ago (needs {})", days((inp.now - a).num_days()), days(rules.min_age_days))),
                _ => {}
            }
        }
        reasons.extend(download_reasons(inp, rules, f));
        let eligible = reasons.is_empty();
        if eligible {
            let (policy, reason) = if league && !watched {
                ("league", format!("{} days after the event", f.delete_after_days))
            } else {
                ("retention", "Watched and old enough; its download has seeded enough".to_owned())
            };
            queue.push(item(f, watched, policy, &reason));
        }
        files.push(CleanupFile {
            file_id: f.id,
            title_id: f.title_id,
            kind: f.kind.clone(),
            title: f.title.clone(),
            label: f.label.clone(),
            path: f.path.clone(),
            size: f.size,
            watched,
            last_played: last,
            added_at: f.added_at.clone(),
            eligible,
            reasons,
            emergency_rank: None,
        });
    }
    // Low space: TV and sports, never movies or Keep titles or what's playing.
    let going: HashSet<i64> = queue.iter().map(|q| q.file_id).collect();
    let mut order: Vec<(usize, bool, String)> = files
        .iter()
        .enumerate()
        .filter(|(_, c)| !going.contains(&c.file_id))
        .filter_map(|(i, c)| {
            let f = &inp.files[i];
            let ok = (f.kind == "series" && !f.episode_ids.is_empty() && (c.watched || rules.emergency_unwatched)) || (f.kind == "sports" && c.watched);
            (ok && f.size > 0 && !f.keep && !playing(inp, f)).then(|| (i, c.watched, c.last_played.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| c.added_at.clone())))
        })
        .collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)).then_with(|| inp.files[a.0].title.cmp(&inp.files[b.0].title)));
    let mut emergency = Vec::new();
    for (rank, (i, watched, _)) in order.into_iter().enumerate() {
        files[i].emergency_rank = Some(rank as i64 + 1);
        emergency.push(item(&inp.files[i], watched, "emergency", "Low on space"));
    }
    (files, queue, emergency)
}

fn item(f: &FileInfo, watched: bool, policy: &str, reason: &str) -> CleanupItem {
    CleanupItem {
        file_id: f.id,
        title_id: f.title_id,
        kind: f.kind.clone(),
        title: f.title.clone(),
        label: f.label.clone(),
        path: f.path.clone(),
        size: f.size,
        watched,
        policy: policy.into(),
        reason: reason.into(),
    }
}

/// Space needed to get back to the floor (0 = fine).
pub fn needed(free: i64, total: i64, floor_percent: i64) -> i64 {
    (total as f64 * floor_percent as f64 / 100.0).ceil() as i64 - free
}

/// The shortest start of the low-space order that frees `need`.
pub fn emergency_prefix(order: &[CleanupItem], need: i64) -> (Vec<CleanupItem>, bool) {
    let mut freed = 0;
    let mut out = Vec::new();
    for o in order {
        if freed >= need {
            break;
        }
        freed += o.size;
        out.push(o.clone());
    }
    (out, freed < need)
}

// ---- Reading what's true now -------------------------------------------------

async fn load_files(state: &AppState) -> anyhow::Result<Vec<FileInfo>> {
    let rows = sqlx::query(
        "SELECT f.id, f.title_id, f.episode_id, f.path, f.size, f.added_at, f.part, t.kind, t.title, t.status, t.keep, t.delete_after_days,
                e.season, e.number, e.air_date
         FROM media_files f JOIN titles t ON t.id = f.title_id LEFT JOIN episodes e ON e.id = f.episode_id
         WHERE f.present = 1 ORDER BY t.sort_title, e.season, e.number, f.path",
    )
    .fetch_all(&state.db)
    .await?;
    // Multi-episode files: every episode pointing at the file.
    let multi: Vec<(String, i64)> = sqlx::query_as("SELECT file_path, id FROM episodes WHERE file_path IS NOT NULL").fetch_all(&state.db).await?;
    let mut by_path: HashMap<String, Vec<i64>> = HashMap::new();
    for (p, e) in multi {
        by_path.entry(p).or_default().push(e);
    }
    Ok(rows
        .into_iter()
        .map(|r| {
            let path: String = r.get("path");
            let kind: String = r.get("kind");
            let mut eps: Vec<i64> = by_path.get(&path).cloned().unwrap_or_default();
            if let Some(e) = r.get::<Option<i64>, _>("episode_id")
                && !eps.contains(&e)
            {
                eps.push(e);
            }
            eps.sort();
            let part: Option<String> = r.get::<Option<String>, _>("part").filter(|p| !p.is_empty());
            let label = match kind.as_str() {
                "movie" => String::new(),
                "sports" => part.clone().unwrap_or_else(|| r.get::<Option<String>, _>("air_date").unwrap_or_default()),
                _ => match (r.get::<Option<i64>, _>("season"), r.get::<Option<i64>, _>("number")) {
                    (Some(s), Some(n)) => format!("S{s:02}E{n:02}{}", if eps.len() > 1 { format!("+{}", eps.len() - 1) } else { String::new() }),
                    _ => String::new(),
                },
            };
            FileInfo {
                id: r.get("id"),
                title_id: r.get("title_id"),
                kind,
                title: r.get("title"),
                title_status: r.get("status"),
                keep: r.get::<i64, _>("keep") != 0,
                delete_after_days: r.get("delete_after_days"),
                path,
                size: r.get("size"),
                added_at: r.get("added_at"),
                episode_ids: eps,
                label,
                part,
                air_date: r.get("air_date"),
            }
        })
        .collect())
}

/// The watched marks of the person whose watching counts, by file path, and
/// what's playing in Jellyfin; once Jellyfin is retired, the marks from its
/// database. Fails when neither can be read.
async fn jellyfin(state: &AppState, inp: &mut Inputs) -> anyhow::Result<()> {
    let want = state.settings.text("cleanup.watched_by");
    let want = if want.trim().is_empty() { state.settings.text("library.jellyfin_username") } else { want };
    let Some(jf) = crate::library::import::Jellyfin::sign_in(state).await? else {
        // Jellyfin retired: what was watched in it, from its database.
        let marks = crate::library::jellyfin_db::marks(state)
            .await?
            .ok_or_else(|| anyhow::anyhow!("neither Jellyfin nor its database is set up, so Matinee can't tell what was watched before it"))?;
        let want = want.trim().to_lowercase();
        if !marks.iter().any(|m| m.user == want) && !marks.is_empty() {
            anyhow::bail!("Jellyfin's database has no watching by {want}");
        }
        inp.watcher = want.clone();
        for m in marks.into_iter().filter(|m| m.user == want && m.played) {
            inp.watched.insert(m.path, (true, m.last_played));
        }
        return Ok(());
    };
    let users = jf.get("Users").await?;
    let user = users
        .as_array()
        .into_iter()
        .flatten()
        .find(|u| u.get("Name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(want.trim())))
        .ok_or_else(|| anyhow::anyhow!("Jellyfin has no user called {want}"))?;
    let uid = user.get("Id").and_then(Value::as_str).unwrap_or_default();
    inp.watcher = user.get("Name").and_then(Value::as_str).unwrap_or_default().to_owned();
    let items = jf.get(&format!("Users/{uid}/Items?Recursive=true&IncludeItemTypes=Movie,Episode&Fields=Path&EnableUserData=true&Filters=IsPlayed")).await?;
    for it in items.get("Items").and_then(Value::as_array).into_iter().flatten() {
        let Some(p) = it.get("Path").and_then(Value::as_str) else { continue };
        let ud = it.get("UserData");
        let played = ud.and_then(|u| u.get("Played")).and_then(Value::as_bool).unwrap_or(false);
        let last = ud.and_then(|u| u.get("LastPlayedDate")).and_then(Value::as_str).map(str::to_owned);
        if played {
            inp.watched.insert(crate::library::import::map_path(state, p), (true, last));
        }
    }
    let sessions = jf.get("Sessions?ActiveWithinSeconds=960").await?;
    for s in sessions.as_array().into_iter().flatten() {
        if let Some(p) = s.pointer("/NowPlayingItem/Path").and_then(Value::as_str) {
            inp.playing_paths.insert(crate::library::import::map_path(state, p));
        }
    }
    Ok(())
}

async fn torrents(state: &AppState) -> anyhow::Result<Option<HashMap<String, Torrent>>> {
    if state.settings.text("qbit.url").trim().is_empty() {
        return Ok(None);
    }
    let v = state.qbit.get_json(state, "torrents/info", None).await?;
    let list = v.as_array().ok_or_else(|| anyhow::anyhow!("qBittorrent sent no torrent list"))?;
    Ok(Some(
        list.iter()
            .map(|t| {
                let hash = t.get("hash").and_then(Value::as_str).unwrap_or_default().to_lowercase();
                (
                    hash.clone(),
                    Torrent {
                        hash,
                        category: t.get("category").and_then(Value::as_str).unwrap_or_default().to_owned(),
                        ratio: t.get("ratio").and_then(Value::as_f64).unwrap_or(0.0),
                        added_on: t.get("added_on").and_then(Value::as_i64).unwrap_or(0),
                        content_path: t.get("content_path").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    },
                )
            })
            .collect(),
    ))
}

pub async fn gather(state: &AppState) -> anyhow::Result<Inputs> {
    let mut inp = Inputs { now: Utc::now(), files: load_files(state).await?, ..Default::default() };
    jellyfin(state, &mut inp).await?;
    // The owner's own watching in Matinee counts too.
    let mine: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT f.path, w.last_played FROM watch_state w JOIN users u ON u.id = w.user_id AND u.role = 'owner'
         JOIN media_files f ON f.present = 1 AND ((w.episode_id IS NOT NULL AND f.episode_id = w.episode_id) OR (w.title_id IS NOT NULL AND f.title_id = w.title_id AND f.episode_id IS NULL))
         WHERE w.played = 1",
    )
    .fetch_all(&state.db)
    .await?;
    for (p, last) in mine {
        inp.watched.entry(p).or_insert((true, last));
    }
    for (t, e) in state.sessions.playing() {
        match e {
            Some(e) => {
                inp.playing_episodes.insert(e);
            }
            None => {
                inp.playing_titles.extend(t);
            }
        }
    }
    // Something playing in a title's folder that isn't one of its files: keep the whole title.
    let folders: Vec<(i64, Option<String>)> = sqlx::query_as("SELECT id, path FROM titles WHERE path IS NOT NULL").fetch_all(&state.db).await?;
    let known: HashSet<&str> = inp.files.iter().map(|f| f.path.as_str()).collect();
    for p in inp.playing_paths.iter().filter(|p| !known.contains(p.as_str())) {
        for (id, dir) in &folders {
            if dir.as_deref().is_some_and(|d| !d.is_empty() && p.starts_with(&format!("{}/", d.trim_end_matches('/')))) {
                inp.playing_titles.insert(*id);
            }
        }
    }
    let links = sqlx::query("SELECT path, hash, client, category, content_path, added_at FROM file_downloads").fetch_all(&state.db).await?;
    for r in links {
        inp.links.entry(r.get("path")).or_default().push(legacy::Link {
            hash: r.get("hash"),
            client: r.get("client"),
            category: r.get("category"),
            content_path: r.get("content_path"),
            added_at: r.get("added_at"),
            release: String::new(),
        });
    }
    inp.torrents = torrents(state).await?;
    let debrid = sqlx::query("SELECT id, hash, category, dest, created_at FROM debrid_downloads WHERE hash IS NOT NULL").fetch_all(&state.db).await?;
    for r in debrid {
        let hash: String = r.get::<String, _>("hash").to_lowercase();
        inp.debrid.insert(hash, DebridRow { id: r.get("id"), category: r.get("category"), dest: r.get("dest"), created_at: r.get("created_at") });
    }
    Ok(inp)
}

fn media_root(state: &AppState) -> String {
    state.settings.text("health.media_path").trim_end_matches('/').to_owned()
}

/// Free and total bytes on the media drive; refuses when it isn't mounted.
pub fn disk(state: &AppState) -> anyhow::Result<(i64, i64)> {
    let root = media_root(state);
    // A drive of its own, or a folder marked as the media folder on purpose.
    if !(Path::new(&root).is_dir() && (crate::health::is_mount_point(&root) || Path::new(&root).join(".matinee-media").exists())) {
        anyhow::bail!("{root} isn't mounted; nothing is cleaned up until it's back");
    }
    let st = rustix::fs::statvfs(root.as_str())?;
    Ok(((st.f_bavail * st.f_frsize) as i64, (st.f_blocks * st.f_frsize) as i64))
}

// ---- Deleting ----------------------------------------------------------------

/// Removes a file or folder, but only inside the media drive's Downloads folder.
async fn remove_download_data(state: &AppState, path: &str) -> anyhow::Result<()> {
    let root = format!("{}/Downloads/", media_root(state));
    let p = Path::new(path);
    if !path.starts_with(&root) || path.contains("/../") || p.components().count() < Path::new(&root).components().count() + 2 {
        anyhow::bail!("{path} isn't inside {root}; left alone");
    }
    let r = match tokio::fs::symlink_metadata(p).await {
        Ok(m) if m.is_dir() => tokio::fs::remove_dir_all(p).await,
        Ok(_) => tokio::fs::remove_file(p).await,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    };
    r.map_err(|e| anyhow::anyhow!("couldn't remove {path}: {e}"))
}

/// Moves a library file into the recycle bin, or deletes it when there's none
/// (or `force`). The media_files row is kept in the bin for a restore.
pub async fn discard(state: &AppState, path: &str, reason: &str, force: bool) -> anyhow::Result<()> {
    let bin = state.settings.text("cleanup.recycle_bin");
    if !force && !bin.trim().is_empty() && Path::new(path).exists() {
        let file = sqlx::query("SELECT title_id, episode_id, size, quality, release_group, added_at, part, part_number FROM media_files WHERE path = ?").bind(path).fetch_optional(&state.db).await?;
        let now = Utc::now();
        let rel = path.strip_prefix(&format!("{}/", media_root(state))).unwrap_or(path.trim_start_matches('/'));
        let dest = PathBuf::from(bin.trim()).join(now.format("%Y%m%d-%H%M%S%.3f").to_string()).join(rel);
        if let Some(d) = dest.parent() {
            tokio::fs::create_dir_all(d).await?;
        }
        if tokio::fs::rename(path, &dest).await.is_err() {
            tokio::fs::copy(path, &dest).await?;
            tokio::fs::remove_file(path).await?;
        }
        let (title, episode, size, info) = match &file {
            Some(r) => (
                r.get::<Option<i64>, _>("title_id"),
                r.get::<Option<i64>, _>("episode_id"),
                r.get::<i64, _>("size"),
                json!({
                    "quality": r.get::<String, _>("quality"), "release_group": r.get::<String, _>("release_group"), "added_at": r.get::<String, _>("added_at"),
                    "part": r.get::<Option<String>, _>("part"), "part_number": r.get::<Option<i64>, _>("part_number"),
                }),
            ),
            None => (None, None, 0, json!({})),
        };
        let purge = now + TimeDelta::days(state.settings.number("cleanup.recycle_days").max(1));
        sqlx::query("INSERT INTO recycle_bin (path, bin_path, size, title_id, episode_id, file, reason, deleted_at, purge_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(path)
            .bind(dest.to_string_lossy().as_ref())
            .bind(size)
            .bind(title)
            .bind(episode)
            .bind(info.to_string())
            .bind(reason)
            .bind(now.to_rfc3339())
            .bind(purge.to_rfc3339())
            .execute(&state.db)
            .await?;
        return Ok(());
    }
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(anyhow::anyhow!("couldn't delete {path}: {e}")),
    }
}

/// Stop downloading what the file was for: the episodes (or that card part,
/// or the movie). The show and its other episodes keep their monitoring.
async fn unmonitor(state: &AppState, f: &FileInfo) -> anyhow::Result<()> {
    match f.kind.as_str() {
        "movie" => {
            sqlx::query("UPDATE titles SET monitored = 0 WHERE id = ?").bind(f.title_id).execute(&state.db).await?;
        }
        "sports" => {
            for e in &f.episode_ids {
                let parts: Option<String> = sqlx::query_scalar("SELECT monitored_parts FROM episodes WHERE id = ?").bind(e).fetch_optional(&state.db).await?.flatten();
                let left: Vec<&str> = parts.as_deref().unwrap_or("").split(',').map(str::trim).filter(|p| !p.is_empty() && Some(*p) != f.part.as_deref()).collect();
                if f.part.is_none() || left.is_empty() {
                    sqlx::query("UPDATE episodes SET monitored = 0 WHERE id = ?").bind(e).execute(&state.db).await?;
                } else {
                    sqlx::query("UPDATE episodes SET monitored_parts = ? WHERE id = ?").bind(left.join(",")).bind(e).execute(&state.db).await?;
                }
            }
        }
        _ => {
            for e in &f.episode_ids {
                sqlx::query("UPDATE episodes SET monitored = 0 WHERE id = ?").bind(e).execute(&state.db).await?;
            }
        }
    }
    Ok(())
}

/// Removes a download no library file needs any more. Returns whether it went.
async fn remove_download(state: &AppState, inp: &mut Inputs, rules: &Rules, link: &legacy::Link, kind: &str) -> anyhow::Result<bool> {
    let still: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM file_downloads d JOIN media_files f ON f.path = d.path AND f.present = 1 WHERE d.hash = ?")
        .bind(&link.hash)
        .fetch_one(&state.db)
        .await?;
    if still > 0 {
        return Ok(false);
    }
    match link.client.as_str() {
        "qbittorrent" => {
            let Some(torrents) = inp.torrents.as_mut() else { return Ok(false) };
            let Some(t) = torrents.get(&link.hash).cloned() else { return Ok(false) };
            if !rules.allows(kind, &t.category) {
                tracing::warn!("kept torrent {} (category {} isn't Matinee's)", t.hash, t.category);
                return Ok(false);
            }
            // Another torrent using the same files: remove only this entry.
            let shared = torrents.values().any(|o| o.hash != t.hash && !t.content_path.is_empty() && o.content_path == t.content_path);
            state
                .qbit
                .post_form(state, "torrents/delete", &[("hashes", t.hash.as_str()), ("deleteFiles", if shared { "false" } else { "true" })])
                .await?;
            torrents.remove(&t.hash);
        }
        "premiumize" => {
            let Some(d) = inp.debrid.get(&link.hash).cloned() else { return Ok(false) };
            if !rules.allows(kind, &d.category) {
                return Ok(false);
            }
            let shared = inp.debrid.values().any(|o| o.id != d.id && o.dest == d.dest);
            if !shared {
                remove_download_data(state, &d.dest).await?;
            }
            let key = crate::debrid::key(state);
            if !key.is_empty() {
                crate::debrid::forget(state, &key, d.id).await;
            }
            sqlx::query("DELETE FROM debrid_downloads WHERE id = ?").bind(d.id).execute(&state.db).await?;
            inp.debrid.remove(&link.hash);
        }
        _ => {
            let Some(content) = &link.content_path else { return Ok(false) };
            if !rules.allows(kind, &link.category) {
                return Ok(false);
            }
            let shared: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM file_downloads WHERE content_path = ? AND hash != ?").bind(content).bind(&link.hash).fetch_one(&state.db).await?;
            if shared == 0 {
                remove_download_data(state, content).await?;
            }
        }
    }
    Ok(true)
}

/// Deletes one library file the janitor's way: unmonitor, delete, then its
/// download once nothing else needs it. Returns the downloads removed.
async fn delete_one(state: &AppState, inp: &mut Inputs, rules: &Rules, f: &FileInfo, it: &CleanupItem) -> anyhow::Result<i64> {
    unmonitor(state, f).await?;
    discard(state, &f.path, &it.reason, it.policy == "emergency").await?;
    let links = inp.links.remove(&f.path).unwrap_or_default();
    sqlx::query("UPDATE media_files SET present = 0 WHERE id = ?").bind(f.id).execute(&state.db).await?;
    sqlx::query("UPDATE episodes SET file_path = NULL WHERE file_path = ?").bind(&f.path).execute(&state.db).await?;
    let mut removed = 0;
    for l in &links {
        match remove_download(state, inp, rules, l, &f.kind).await {
            Ok(true) => removed += 1,
            Ok(false) => {}
            Err(e) => tracing::warn!("clean-up: {}: {e:#}", f.path),
        }
    }
    sqlx::query("DELETE FROM file_downloads WHERE path = ?").bind(&f.path).execute(&state.db).await?;
    let what = if f.label.is_empty() { f.title.clone() } else { format!("{} {}", f.title, f.label) };
    let verb = if it.policy == "emergency" { "Deleted to free space" } else { "Cleaned up" };
    state
        .events
        .emit(
            EventInput::new("cleanup.deleted", Level::Info, "cleanup", format!("{verb}: {what} ({})", crate::health::human_bytes(f.size.max(0) as u64)))
                .data(json!({ "file_id": f.id, "title_id": f.title_id, "path": f.path, "size": f.size, "policy": it.policy, "reason": it.reason, "downloads_removed": removed })),
        )
        .await;
    Ok(removed)
}

/// Empties recycle-bin entries past their date.
async fn purge_bin(state: &AppState) -> anyhow::Result<usize> {
    let now = Utc::now().to_rfc3339();
    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT id, bin_path FROM recycle_bin WHERE purge_at <= ?").bind(&now).fetch_all(&state.db).await?;
    for (id, p) in &rows {
        match tokio::fs::remove_file(p).await {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!("recycle bin: {p}: {e}");
                continue;
            }
        }
        // Tidy the empty folders it leaves behind (never the bin itself).
        let bin = state.settings.text("cleanup.recycle_bin");
        let mut dir = Path::new(p).parent();
        while let Some(d) = dir {
            if Path::new(bin.trim()) == d || !d.starts_with(bin.trim()) || std::fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
        sqlx::query("DELETE FROM recycle_bin WHERE id = ?").bind(id).execute(&state.db).await?;
    }
    Ok(rows.len())
}

async fn save(state: &AppState, id: i64, report: &CleanupReport) {
    let _ = sqlx::query("UPDATE cleanup_passes SET finished_at = ?, ok = ?, error = ?, report = ? WHERE id = ?")
        .bind(&report.finished_at)
        .bind(report.ok)
        .bind(&report.error)
        .bind(serde_json::to_string(report).unwrap_or_default())
        .bind(id)
        .execute(&state.db)
        .await;
    let _ = sqlx::query("DELETE FROM cleanup_passes WHERE id NOT IN (SELECT id FROM cleanup_passes ORDER BY id DESC LIMIT 48)").execute(&state.db).await;
}

/// One clean-up pass (the hourly task).
pub async fn run(state: &AppState) -> anyhow::Result<String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Ok("Already running".into());
    }
    let out = run_inner(state).await;
    RUNNING.store(false, Ordering::SeqCst);
    out
}

async fn run_inner(state: &AppState) -> anyhow::Result<String> {
    let started = Utc::now().to_rfc3339();
    let id: i64 = sqlx::query_scalar("INSERT INTO cleanup_passes (started_at) VALUES (?) RETURNING id").bind(&started).fetch_one(&state.db).await?;
    let rules = Rules::from(state);
    let dry = state.settings.bool("cleanup.dry_run");
    let mut report = CleanupReport { started_at: Some(started), dry_run: dry, min_free_percent: rules.min_free_percent, ..Default::default() };
    let result: anyhow::Result<String> = async {
        // Once: what the old apps knew (which download each file came from, keep tags).
        let done: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM events WHERE kind = 'cleanup.legacy'").fetch_one(&state.db).await?;
        if done == 0 {
            legacy::import(state).await?;
        }
        let (free, total) = disk(state)?;
        report.free_bytes = free;
        report.total_bytes = total;
        let mut inp = gather(state).await?;
        let (files, queue, order) = plan(&inp, &rules);
        let need_after = needed(free + queue.iter().map(|q| q.size).sum::<i64>(), total, rules.min_free_percent);
        let (emergency, short) = if rules.emergency && need_after > 0 { emergency_prefix(&order, need_after) } else { (Vec::new(), rules.emergency && need_after > 0) };
        report.short = short;
        report.free_after = free + queue.iter().chain(&emergency).map(|q| q.size).sum::<i64>();
        report.files = files;
        report.queue = queue.iter().chain(&emergency).cloned().collect();
        if dry {
            return Ok(format!("Practice run: {} would go ({})", report.queue.len(), crate::health::human_bytes(report.queue.iter().map(|q| q.size.max(0) as u64).sum())));
        }
        let by_id: HashMap<i64, FileInfo> = inp.files.iter().map(|f| (f.id, f.clone())).collect();
        for it in &queue {
            let Some(f) = by_id.get(&it.file_id) else { continue };
            match delete_one(state, &mut inp, &rules, f, it).await {
                Ok(n) => {
                    report.deleted += 1;
                    report.freed += f.size;
                    report.torrents_removed += n;
                }
                Err(e) => tracing::warn!("clean-up: {}: {e:#}", f.path),
            }
        }
        // Low space: one at a time, measuring again after each.
        if rules.emergency {
            let mut short = false;
            for it in &order {
                let (free, total) = disk(state)?;
                if needed(free, total, rules.min_free_percent) <= 0 {
                    break;
                }
                let Some(f) = by_id.get(&it.file_id) else { continue };
                match delete_one(state, &mut inp, &rules, f, it).await {
                    Ok(n) => {
                        report.deleted += 1;
                        report.freed += f.size;
                        report.torrents_removed += n;
                    }
                    Err(e) => tracing::warn!("clean-up: {}: {e:#}", f.path),
                }
            }
            let (free, total) = disk(state)?;
            if needed(free, total, rules.min_free_percent) > 0 {
                short = true;
                state
                    .events
                    .emit(EventInput::new("cleanup.short", Level::Error, "cleanup", format!("The media drive is still below {}% free, and nothing else is allowed to go", rules.min_free_percent)))
                    .await;
            }
            report.short = short;
        }
        purge_bin(state).await?;
        let (free, _) = disk(state)?;
        report.free_after = free;
        Ok(format!("Deleted {} files ({}), removed {} downloads", report.deleted, crate::health::human_bytes(report.freed.max(0) as u64), report.torrents_removed))
    }
    .await;
    report.finished_at = Some(Utc::now().to_rfc3339());
    match &result {
        Ok(_) => report.ok = true,
        Err(e) => report.error = Some(format!("{e:#}")),
    }
    save(state, id, &report).await;
    result
}

// ---- The Clean-up page ---------------------------------------------------------

pub async fn latest(state: &AppState) -> anyhow::Result<Option<CleanupReport>> {
    let r: Option<String> = sqlx::query_scalar("SELECT report FROM cleanup_passes WHERE finished_at IS NOT NULL ORDER BY id DESC LIMIT 1").fetch_optional(&state.db).await?;
    Ok(r.and_then(|r| serde_json::from_str(&r).ok()))
}

async fn status(State(state): State<AppState>, _: Owner) -> AppResult<Json<CleanupStatus>> {
    let report = latest(&state).await?;
    let recycle = sqlx::query("SELECT b.id, b.path, b.size, b.title_id, COALESCE(t.title, '') AS title, b.reason, b.deleted_at, b.purge_at FROM recycle_bin b LEFT JOIN titles t ON t.id = b.title_id ORDER BY b.id DESC LIMIT 500")
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .map(|r| RecycledFile {
            id: r.get("id"),
            path: r.get("path"),
            size: r.get("size"),
            title_id: r.get("title_id"),
            title: r.get("title"),
            reason: r.get("reason"),
            deleted_at: r.get("deleted_at"),
            purge_at: r.get("purge_at"),
        })
        .collect();
    let actions = sqlx::query("SELECT at, kind, message FROM events WHERE kind LIKE 'cleanup.%' ORDER BY id DESC LIMIT 100")
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .map(|r| CleanupAction { at: r.get("at"), kind: r.get("kind"), message: r.get("message") })
        .collect();
    Ok(Json(CleanupStatus { report, running: RUNNING.load(Ordering::SeqCst), recycle, actions }))
}

async fn run_now(State(state): State<AppState>, _: Owner) -> AppResult<Json<String>> {
    if RUNNING.load(Ordering::SeqCst) {
        return Ok(Json("Already running".into()));
    }
    tokio::spawn(async move {
        if let Err(e) = run(&state).await {
            tracing::warn!("clean-up: {e:#}");
        }
    });
    Ok(Json("Started".into()))
}

async fn import_legacy(State(state): State<AppState>, _: Owner) -> AppResult<Json<String>> {
    Ok(Json(legacy::import(&state).await?))
}

/// Puts a file back where it was.
pub async fn restore(state: &AppState, id: i64) -> AppResult<String> {
    let r = sqlx::query("SELECT path, bin_path, size, title_id, episode_id, file FROM recycle_bin WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let (path, bin): (String, String) = (r.get("path"), r.get("bin_path"));
    if Path::new(&path).exists() {
        return Err(AppError::BadRequest(format!("There's already a file at {path}")));
    }
    if let Some(d) = Path::new(&path).parent() {
        tokio::fs::create_dir_all(d).await.map_err(anyhow::Error::from)?;
    }
    if tokio::fs::rename(&bin, &path).await.is_err() {
        tokio::fs::copy(&bin, &path).await.map_err(anyhow::Error::from)?;
        tokio::fs::remove_file(&bin).await.map_err(anyhow::Error::from)?;
    }
    let info: Value = serde_json::from_str(&r.get::<String, _>("file")).unwrap_or(Value::Null);
    let s = |k: &str| info.get(k).and_then(Value::as_str).map(str::to_owned);
    let (title, episode): (Option<i64>, Option<i64>) = (r.get("title_id"), r.get("episode_id"));
    sqlx::query(
        "INSERT INTO media_files (title_id, episode_id, path, size, quality, release_group, added_at, present, part, part_number) VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?, ?)
         ON CONFLICT (path) DO UPDATE SET title_id = excluded.title_id, episode_id = excluded.episode_id, size = excluded.size, quality = excluded.quality,
            release_group = excluded.release_group, added_at = excluded.added_at, present = 1, part = excluded.part, part_number = excluded.part_number",
    )
    .bind(title)
    .bind(episode)
    .bind(&path)
    .bind(r.get::<i64, _>("size"))
    .bind(s("quality").unwrap_or_default())
    .bind(s("release_group").unwrap_or_default())
    .bind(s("added_at").unwrap_or_else(|| Utc::now().to_rfc3339()))
    .bind(s("part"))
    .bind(info.get("part_number").and_then(Value::as_i64))
    .execute(&state.db)
    .await?;
    if let Some(e) = episode.filter(|_| s("part").is_none()) {
        sqlx::query("UPDATE episodes SET file_path = ? WHERE id = ? AND file_path IS NULL").bind(&path).bind(e).execute(&state.db).await?;
    }
    sqlx::query("DELETE FROM recycle_bin WHERE id = ?").bind(id).execute(&state.db).await?;
    state.events.emit(EventInput::new("cleanup.restored", Level::Info, "cleanup", format!("Put back {path}"))).await;
    Ok(path)
}

async fn restore_api(State(state): State<AppState>, _: Owner, UrlPath(id): UrlPath<i64>) -> AppResult<Json<String>> {
    Ok(Json(restore(&state, id).await?))
}

async fn purge_api(State(state): State<AppState>, _: Owner, UrlPath(id): UrlPath<i64>) -> AppResult<Json<()>> {
    let p: String = sqlx::query_scalar("SELECT bin_path FROM recycle_bin WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    match tokio::fs::remove_file(&p).await {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(anyhow::anyhow!("couldn't delete {p}: {e}").into()),
    }
    sqlx::query("DELETE FROM recycle_bin WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(Json(()))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/cleanup", get(status))
        .route("/api/cleanup/run", post(run_now))
        .route("/api/cleanup/import-legacy", post(import_legacy))
        .route("/api/cleanup/recycle/{id}/restore", post(restore_api))
        .route("/api/cleanup/recycle/{id}", delete(purge_api))
}

/// Records which download a freshly imported file came from.
pub async fn link_import(state: &AppState, paths: &[String], hash: &str, route: &str, category: &str, content_path: &str, release: &str) -> anyhow::Result<()> {
    let now = Utc::now().to_rfc3339();
    let added: Option<String> = if route == "premiumize" {
        sqlx::query_scalar("SELECT created_at FROM debrid_downloads WHERE hash = ? ORDER BY id DESC LIMIT 1").bind(hash.to_lowercase()).fetch_optional(&state.db).await?
    } else {
        None
    };
    for p in paths {
        sqlx::query("DELETE FROM file_downloads WHERE path = ?").bind(p).execute(&state.db).await?;
        sqlx::query("INSERT INTO file_downloads (path, hash, client, category, content_path, added_at, source, at, release) VALUES (?, ?, ?, ?, ?, ?, 'matinee', ?, ?)")
            .bind(p)
            .bind(hash.to_lowercase())
            .bind(route)
            .bind(category)
            .bind(content_path)
            .bind(&added)
            .bind(&now)
            .bind(release)
            .execute(&state.db)
            .await?;
    }
    Ok(())
}

/// The free-space floor, for the downloader: whether `size` more bytes fit.
pub fn fits(state: &AppState, size: i64) -> bool {
    match disk(state) {
        Ok((free, total)) => needed(free - size.max(0), total, state.settings.number("cleanup.min_free_percent")) <= 0,
        Err(_) => true,
    }
}
