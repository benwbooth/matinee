//! Matinee's own indexers: Cardigann definitions (Prowlarr's files) run
//! natively, the indexer list imported from Jackett, and the search behind
//! "Stream now / Download" on title and episode pages.

pub mod definition;
pub mod engine;
pub mod filters;
pub mod release;
pub mod template;
pub mod torznab;

use crate::auth::{Owner, User};
use crate::error::{bad, AppError, AppResult};
use crate::events::EventInput;
use crate::AppState;
use axum::extract::{Path, Query as Q, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{TimeDelta, Utc};
use definition::Definition;
use engine::{Indexer, Query, Release};
use matinee_core::*;
use serde::Deserialize;
use sqlx::Row;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

/// Sites see a current desktop browser.
pub const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

/// The loaded definition files, by id.
#[derive(Clone, Default)]
pub struct Indexers {
    defs: Arc<RwLock<HashMap<String, Arc<Definition>>>>,
}

impl Indexers {
    pub fn get(&self, id: &str) -> Option<Arc<Definition>> {
        self.defs.read().unwrap().get(id).cloned()
    }

    pub fn count(&self) -> usize {
        self.defs.read().unwrap().len()
    }

    /// Loads the definitions: Matinee's own copy, else Prowlarr's folder.
    pub fn load(&self, state: &AppState) {
        let own = own_dir(state);
        let fallback = PathBuf::from(state.settings.text("indexers.prowlarr_definitions"));
        let mut map = HashMap::new();
        // Lowest first: Jackett's (only for sites Prowlarr lacks), Prowlarr's folder, our own copy.
        for dir in [jackett_defs_dir(state), fallback, own] {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                let path = e.path();
                if path.extension().is_some_and(|x| x == "yml") {
                    match std::fs::read_to_string(&path).map_err(anyhow::Error::from).and_then(|y| Definition::parse(&y)) {
                        Ok(d) if !d.id.is_empty() => {
                            map.insert(d.id.clone(), Arc::new(d));
                        }
                        Ok(_) => {}
                        Err(e) => tracing::debug!(file = %path.display(), "skipping definition: {e}"),
                    }
                }
            }
        }
        map.insert(TORZNAB.into(), Arc::new(torznab_definition()));
        tracing::info!("{} indexer definitions loaded", map.len());
        *self.defs.write().unwrap() = map;
    }

    /// Loads definitions, fetches them if there are none, and imports Jackett's
    /// indexers the first time.
    pub fn start(state: AppState) {
        tokio::spawn(async move {
            state.indexers.load(&state);
            if (std::fs::read_dir(own_dir(&state)).map(|d| d.count()).unwrap_or(0) == 0 || std::fs::read_dir(jackett_defs_dir(&state)).map(|d| d.count()).unwrap_or(0) < 10)
                && let Err(e) = sync_definitions(&state).await {
                    tracing::warn!("couldn't download indexer definitions: {e:#}");
                }
            let none: bool = sqlx::query_scalar("SELECT COUNT(*) = 0 FROM indexers").fetch_one(&state.db).await.unwrap_or(false);
            if none {
                match import_jackett(&state).await {
                    Ok(n) if n > 0 => tracing::info!("imported {n} indexers from Jackett"),
                    Ok(_) => {}
                    Err(e) => tracing::info!("no Jackett indexers to import: {e:#}"),
                }
                match import_prowlarr(&state).await {
                    Ok(summary) => tracing::info!("{summary}"),
                    Err(e) => tracing::info!("no Prowlarr indexers to import: {e:#}"),
                }
            }
        });
    }
}

fn own_dir(state: &AppState) -> PathBuf {
    state.config.data_dir.join("definitions")
}

/// Jackett's definition files for sites Prowlarr's set doesn't have.
fn jackett_defs_dir(state: &AppState) -> PathBuf {
    state.config.data_dir.join("definitions-jackett")
}

/// The pseudo-definition behind a plain Torznab feed (URL + API key).
pub const TORZNAB: &str = "torznab";

fn torznab_definition() -> Definition {
    let setting = |name: &str, label: &str, kind: &str| definition::Setting { name: name.into(), kind: kind.into(), label: label.into(), ..Default::default() };
    Definition {
        id: TORZNAB.into(),
        name: "Torznab feed".into(),
        description: "Any Torznab indexer by its address and API key (Jackett, another Prowlarr, a tracker's own feed).".into(),
        language: "en-US".into(),
        kind: "private".into(),
        settings: vec![setting("url", "Torznab address (…/api)", "text"), setting("apikey", "API key", "password")],
        ..Default::default()
    }
}

/// Fetches Jackett's definition for a site (through the VPN) into our Jackett folder.
async fn fetch_jackett_definition(state: &AppState, id: &str) -> anyhow::Result<Arc<Definition>> {
    let url = format!("https://raw.githubusercontent.com/Jackett/Jackett/master/src/Jackett.Common/Definitions/{}.yml", id.to_lowercase());
    let text = http(state)?.get(&url).send().await?.error_for_status()?.text().await?;
    let def = Definition::parse(&text)?;
    let dir = jackett_defs_dir(state);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(format!("{}.yml", id.to_lowercase())), &text)?;
    let def = Arc::new(def);
    state.indexers.defs.write().unwrap().insert(def.id.clone(), def.clone());
    if def.id != id {
        state.indexers.defs.write().unwrap().insert(id.to_owned(), def.clone());
    }
    Ok(def)
}

/// One indexer, ready to search.
pub enum Ix {
    Cardigann(Box<Indexer>),
    Torznab(torznab::Torznab),
}

impl Ix {
    pub fn id(&self) -> i64 {
        match self {
            Ix::Cardigann(i) => i.id,
            Ix::Torznab(t) => t.id,
        }
    }
    pub fn name(&self) -> String {
        match self {
            Ix::Cardigann(i) => i.name.clone(),
            Ix::Torznab(t) => t.name.clone(),
        }
    }
    pub async fn search(&self, http: &reqwest::Client, q: &Query) -> anyhow::Result<Vec<Release>> {
        match self {
            Ix::Cardigann(i) => engine::search(http, i, q).await,
            Ix::Torznab(t) => torznab::search(http, t, q).await,
        }
    }
}

async fn load_any(state: &AppState, row: &sqlx::sqlite::SqliteRow) -> Option<Ix> {
    if row.get::<String, _>("definition") == TORZNAB {
        let saved: HashMap<String, String> = serde_json::from_str(&row.get::<String, _>("settings")).unwrap_or_default();
        return Some(Ix::Torznab(torznab::Torznab {
            id: row.get("id"),
            name: row.get("name"),
            url: saved.get("url").cloned().unwrap_or_default(),
            api_key: saved.get("apikey").cloned().unwrap_or_default(),
        }));
    }
    load_indexer(state, row).await.map(|i| Ix::Cardigann(Box::new(i)))
}

/// An HTTP client for indexer traffic: always through the VPN proxy.
pub fn http(state: &AppState) -> anyhow::Result<reqwest::Client> {
    let proxy = state.settings.text("vpn.proxy_url");
    if proxy.is_empty() {
        anyhow::bail!("no VPN proxy set; indexer traffic only goes through the VPN");
    }
    Ok(reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(&proxy)?)
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .cookie_store(true)
        .build()?)
}

/// Downloads Prowlarr's definitions package and swaps it in.
pub async fn sync_definitions(state: &AppState) -> anyhow::Result<String> {
    let url = state.settings.text("indexers.definitions_url");
    let bytes = http(state)?.get(&url).timeout(Duration::from_secs(120)).send().await?.error_for_status()?.bytes().await?;
    let dir = own_dir(state);
    let tmp = state.config.data_dir.join("definitions.new");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut n = 0;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let Some(name) = f.enclosed_name().and_then(|p| p.file_name().map(|n| n.to_owned())) else { continue };
        if !name.to_string_lossy().ends_with(".yml") {
            continue;
        }
        let mut out = std::fs::File::create(tmp.join(name))?;
        std::io::copy(&mut f, &mut out)?;
        n += 1;
    }
    if n < 50 {
        anyhow::bail!("the package only had {n} definitions; keeping the current ones");
    }
    let old = state.config.data_dir.join("definitions.old");
    let _ = std::fs::remove_dir_all(&old);
    if dir.exists() {
        std::fs::rename(&dir, &old)?;
    }
    std::fs::rename(&tmp, &dir)?;
    let _ = std::fs::remove_dir_all(&old);
    // Jackett's whole set too (sites Prowlarr lacks); Prowlarr's version wins where both have one.
    let jackett = match sync_jackett_definitions(state).await {
        Ok(j) => j,
        Err(e) => {
            tracing::warn!("couldn't update Jackett's definitions: {e:#}");
            String::from("Jackett's not updated")
        }
    };
    state.indexers.load(state);
    Ok(format!("{n} Prowlarr definitions; {jackett}"))
}

/// Mirrors Jackett's definition folder from its GitHub source tree: one listing
/// call, then only the files whose content hash changed.
pub async fn sync_jackett_definitions(state: &AppState) -> anyhow::Result<String> {
    let http = http(state)?;
    let list: Vec<serde_json::Value> = http
        .get("https://api.github.com/repos/Jackett/Jackett/contents/src/Jackett.Common/Definitions")
        .header("accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let dir = jackett_defs_dir(state);
    std::fs::create_dir_all(&dir)?;
    let manifest_path = dir.join(".shas.json");
    let mut manifest: HashMap<String, String> = std::fs::read(&manifest_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let wanted: Vec<(String, String, String)> = list
        .iter()
        .filter_map(|f| {
            let name = f.get("name")?.as_str()?;
            if !name.ends_with(".yml") {
                return None;
            }
            Some((name.to_owned(), f.get("sha")?.as_str()?.to_owned(), f.get("download_url")?.as_str()?.to_owned()))
        })
        .collect();
    let changed: Vec<(String, String, String)> = wanted.iter().filter(|(n, sha, _)| manifest.get(n) != Some(sha) || !dir.join(n).exists()).cloned().collect();
    let mut fetched = 0;
    for batch in changed.chunks(8) {
        let jobs: Vec<_> = batch
            .iter()
            .map(|(name, sha, url)| {
                let (http, url, name, sha) = (http.clone(), url.clone(), name.clone(), sha.clone());
                tokio::spawn(async move { (name, sha, async { http.get(&url).send().await?.error_for_status()?.text().await }.await) })
            })
            .collect();
        for j in jobs {
            if let Ok((name, sha, Ok(text))) = j.await {
                if std::fs::write(dir.join(&name), text).is_ok() {
                    manifest.insert(name, sha);
                    fetched += 1;
                }
            }
        }
    }
    // Files Jackett removed go too.
    let names: std::collections::HashSet<&String> = wanted.iter().map(|(n, _, _)| n).collect();
    manifest.retain(|n, _| names.contains(n));
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(".yml") && !names.contains(&n) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    std::fs::write(&manifest_path, serde_json::to_vec(&manifest)?)?;
    Ok(format!("{} Jackett definitions ({fetched} updated)", wanted.len()))
}

/// Jackett's setting ids are its labels squashed ("Sort requested from site" → "sortrequestedfromsite").
fn squash(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == '(' || *c == ')' || *c == '.' || *c == '-').collect()
}

/// Brings Jackett's configured indexers across (skipping ones already here).
pub async fn import_jackett(state: &AppState) -> anyhow::Result<usize> {
    let dir = PathBuf::from(state.settings.text("indexers.jackett_dir"));
    let mut added = 0;
    for e in std::fs::read_dir(&dir)?.flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let id = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let def = match state.indexers.get(&id).or_else(|| state.indexers.get(&id.to_lowercase())) {
            Some(d) => d,
            // Not in Prowlarr's set: use Jackett's own definition for it.
            None => match fetch_jackett_definition(state, &id).await {
                Ok(d) => d,
                Err(e) => {
                    tracing::info!("Jackett indexer {id} has no definition here or at Jackett ({e:#}); skipped");
                    continue;
                }
            },
        };
        let exists: bool = sqlx::query_scalar("SELECT COUNT(*) > 0 FROM indexers WHERE definition = ?").bind(&def.id).fetch_one(&state.db).await?;
        if exists {
            continue;
        }
        let items: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        let jackett: HashMap<String, String> = items
            .iter()
            .filter_map(|i| {
                let id = i.get("id")?.as_str()?.to_owned();
                let v = match i.get("value")? {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Bool(b) => b.to_string(),
                    serde_json::Value::Number(n) => n.to_string(),
                    serde_json::Value::Array(a) => a.first().map(|x| x.as_str().map(str::to_owned).unwrap_or_else(|| x.to_string())).unwrap_or_default(),
                    _ => return None,
                };
                Some((id, v))
            })
            .collect();
        let mut settings: HashMap<String, String> = HashMap::new();
        if let Some(site) = jackett.get("sitelink").filter(|s| !s.is_empty()) {
            settings.insert("sitelink".into(), site.clone());
        }
        if let Some(c) = jackett.get("cookieheader").filter(|s| !s.is_empty()) {
            settings.insert("cookie".into(), c.clone());
        }
        for s in &def.settings {
            if let Some(v) = jackett.get(&squash(&s.label)).or(jackett.get(&s.name))
                && !v.is_empty() && s.kind != "info" {
                    settings.insert(s.name.clone(), v.clone());
                }
        }
        sqlx::query("INSERT INTO indexers (definition, name, settings) VALUES (?, ?, ?)")
            .bind(&def.id)
            .bind(&def.name)
            .bind(serde_json::to_string(&settings)?)
            .execute(&state.db)
            .await?;
        added += 1;
    }
    if added > 0 {
        state.events.emit(EventInput::new("indexers.imported", Level::Info, "indexers", format!("Imported {added} indexers from Jackett"))).await;
    }
    Ok(added)
}

/// A configured indexer, ready to search (None when its definition is gone).
async fn load_indexer(state: &AppState, row: &sqlx::sqlite::SqliteRow) -> Option<Indexer> {
    let def = state.indexers.get(&row.get::<String, _>("definition")).filter(|d| d.id != TORZNAB)?;
    let mut settings = def.defaults();
    let saved: HashMap<String, String> = serde_json::from_str(&row.get::<String, _>("settings")).unwrap_or_default();
    settings.extend(saved.into_iter().filter(|(_, v)| !v.is_empty()));
    Some(Indexer { id: row.get("id"), name: row.get("name"), def: (*def).clone(), settings })
}

/// Searches every enabled indexer at once. Failing indexers back off.
pub async fn search_all(state: &AppState, queries: &[Query]) -> (Vec<Release>, Vec<(String, String)>, Vec<String>) {
    let now = Utc::now().to_rfc3339();
    let rows = sqlx::query("SELECT * FROM indexers WHERE enabled = 1 AND (disabled_until IS NULL OR disabled_until < ?) ORDER BY priority, id")
        .bind(&now)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    let http = match http(state) {
        Ok(h) => h,
        Err(e) => return (Vec::new(), vec![("VPN".into(), e.to_string())], Vec::new()),
    };
    let mut jobs = Vec::new();
    let mut searched = Vec::new();
    for row in &rows {
        let Some(ix) = load_any(state, row).await else { continue };
        searched.push(ix.name());
        let (http, state, queries) = (http.clone(), state.clone(), queries.to_vec());
        jobs.push(tokio::spawn(async move {
            let started = Instant::now();
            let mut found = Vec::new();
            let mut error = None;
            for q in &queries {
                match tokio::time::timeout(Duration::from_secs(25), ix.search(&http, q)).await {
                    Ok(Ok(r)) => found.extend(r),
                    Ok(Err(e)) => error = Some(format!("{e:#}")),
                    Err(_) => error = Some("took too long".into()),
                }
            }
            record(&state, ix.id(), &queries, found.len(), started.elapsed(), error.as_deref().filter(|_| found.is_empty())).await;
            (ix.name(), found, error)
        }));
    }
    let mut releases = Vec::new();
    let mut errors = Vec::new();
    for j in jobs {
        if let Ok((name, found, err)) = j.await {
            if found.is_empty()
                && let Some(e) = err {
                    errors.push((name, e));
                }
            releases.extend(found);
        }
    }
    (releases, errors, searched)
}

/// Logs a search and updates the indexer's health (backing off after repeated failures).
async fn record(state: &AppState, id: i64, queries: &[Query], results: usize, took: Duration, error: Option<&str>) {
    let q = queries.iter().map(engine::keywords_for).collect::<Vec<_>>().join(" | ");
    let _ = sqlx::query("INSERT INTO indexer_queries (indexer_id, query, results, ms, error) VALUES (?, ?, ?, ?, ?)")
        .bind(id)
        .bind(&q)
        .bind(results as i64)
        .bind(took.as_millis() as i64)
        .bind(error)
        .execute(&state.db)
        .await;
    let now = Utc::now();
    match error {
        None => {
            let _ = sqlx::query("UPDATE indexers SET last_ok = ?, last_error = NULL, failures = 0, disabled_until = NULL WHERE id = ?").bind(now.to_rfc3339()).bind(id).execute(&state.db).await;
        }
        Some(e) => {
            let failures: i64 = sqlx::query_scalar("UPDATE indexers SET failures = failures + 1, last_error = ? WHERE id = ? RETURNING failures").bind(e).bind(id).fetch_one(&state.db).await.unwrap_or(1);
            // Like Prowlarr: after a few failures in a row, rest it for 5 min, then 15, 30, 60 ... up to a day.
            if failures >= 3 {
                let mins = [5, 15, 30, 60, 180, 360, 720, 1440][((failures - 3) as usize).min(7)];
                let until = now + TimeDelta::minutes(mins);
                let _ = sqlx::query("UPDATE indexers SET disabled_until = ? WHERE id = ?").bind(until.to_rfc3339()).bind(id).execute(&state.db).await;
                if failures == 3 {
                    let name: String = sqlx::query_scalar("SELECT name FROM indexers WHERE id = ?").bind(id).fetch_one(&state.db).await.unwrap_or_default();
                    state.events.emit(EventInput::new("indexers.failing", Level::Warning, "indexers", format!("{name} keeps failing ({e}); resting it for a while"))).await;
                }
            }
        }
    }
}

/// Names a release may go by for a catalog title.
fn title_names(title: &str, original: Option<&str>, year: Option<i64>) -> Vec<String> {
    let mut out = Vec::new();
    let paren = regex::Regex::new(r"\s*\((\d{4}|[A-Z]{2})\)\s*$").unwrap();
    for t in [Some(title), original].into_iter().flatten() {
        let n = release::normalize(t);
        let bare = release::normalize(&paren.replace(t, ""));
        for x in [n, bare.clone()] {
            if !x.is_empty() && !out.contains(&x) {
                out.push(x.clone());
            }
        }
        // "The Office" ↔ "Office"
        if let Some(rest) = bare.strip_prefix("the ") {
            out.push(rest.to_owned());
        }
        if let Some(y) = year {
            out.push(format!("{bare} {y}"));
        }
    }
    out
}

/// Search words for a title: punctuation out, "(2024)" kept only as the year.
fn search_words(title: &str) -> String {
    let paren = regex::Regex::new(r"\s*\((\d{4}|[A-Z]{2})\)\s*$").unwrap();
    let t = paren.replace(title, "").replace(['\'', '’'], "");
    t.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Deserialize)]
struct SourcesQuery {
    title_id: Option<i64>,
    episode_id: Option<i64>,
}

/// Releases for a movie or an episode, matched, checked against Premiumize's cache, ranked.
async fn sources(State(state): State<AppState>, user: User, q: Q<SourcesQuery>) -> AppResult<Json<SourcesReply>> {
    if matches!(user.role, Role::Kid | Role::Guest) {
        return Err(AppError::Forbidden);
    }
    let (title_id, season, episode) = match (q.episode_id, q.title_id) {
        (Some(e), _) => {
            let r = sqlx::query("SELECT title_id, season, number FROM episodes WHERE id = ?").bind(e).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
            (r.get::<i64, _>("title_id"), Some(r.get::<i64, _>("season")), Some(r.get::<i64, _>("number")))
        }
        (None, Some(t)) => (t, None, None),
        _ => return Err(bad("Say which title or episode.")),
    };
    let t = sqlx::query("SELECT kind, title, original_title, year FROM titles WHERE id = ?").bind(title_id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let (kind, title, original, year): (String, String, Option<String>, Option<i64>) = (t.get("kind"), t.get("title"), t.get("original_title"), t.get("year"));
    let ids: Vec<(String, String)> = sqlx::query_as("SELECT kind, value FROM external_ids WHERE title_id = ?").bind(title_id).fetch_all(&state.db).await?;
    let id_of = |k: &str| ids.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.clone());
    let words = search_words(&title);
    let mut queries = Vec::new();
    if kind == "movie" {
        queries.push(Query {
            keywords: match year { Some(y) => format!("{words} {y}"), None => words.clone() },
            mode: "movie-search".into(),
            imdb: id_of("imdb"),
            tmdb: id_of("tmdb").and_then(|v| v.parse().ok()),
            year,
            categories: vec![2000],
            ..Default::default()
        });
    } else {
        let base = Query { keywords: words.clone(), mode: "tv-search".into(), imdb: id_of("imdb"), tvdb: id_of("tvdb").and_then(|v| v.parse().ok()), categories: vec![5000], ..Default::default() };
        // The episode itself, and its season pack.
        queries.push(Query { season, episode, ..base.clone() });
        if season.is_some() {
            queries.push(Query { season, episode: None, ..base });
        }
    }
    let (found, errors, searched) = search_all(&state, &queries).await;
    let names = title_names(&title, original.as_deref(), year);

    // Keep what matches; one entry per torrent (the best-seeded copy).
    let mut by_key: HashMap<String, (Release, release::Parsed)> = HashMap::new();
    for r in found {
        let p = release::parse(&r.title);
        if !release::matches(&p, &names, year, season, episode) {
            continue;
        }
        let key = r.infohash.clone().unwrap_or_else(|| format!("{}|{}", release::normalize(&r.title), r.size / 1_000_000));
        match by_key.get(&key) {
            Some((old, _)) if old.seeders.unwrap_or(0) >= r.seeders.unwrap_or(0) => {}
            _ => {
                by_key.insert(key, (r, p));
            }
        }
    }
    let mut list: Vec<(Release, release::Parsed)> = by_key.into_values().collect();
    list.sort_by_key(|(r, p)| -release::score(p, false, r.seeders, r.size, p.pack));
    list.truncate(80);

    // Read magnets from detail pages for the best few that need it.
    let http = http(&state).ok();
    if let Some(http) = &http {
        let mut jobs = Vec::new();
        for (i, (r, _)) in list.iter().enumerate().filter(|(_, (r, _))| r.needs_resolve).take(20) {
            let row = sqlx::query("SELECT * FROM indexers WHERE id = ?").bind(r.indexer_id).fetch_optional(&state.db).await?;
            if let Some(ix) = match row { Some(row) => load_indexer(&state, &row).await, None => None } {
                let (http, r) = (http.clone(), r.clone());
                jobs.push((i, tokio::spawn(async move { tokio::time::timeout(Duration::from_secs(15), engine::resolve(&http, &ix, &r)).await })));
            }
        }
        for (i, j) in jobs {
            if let Ok(Ok(Ok(r))) = j.await {
                list[i].0 = r;
            }
        }
    }

    // Detail pages can reveal two sites listing the same torrent: keep one.
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut keep = vec![true; list.len()];
    for (i, (r, _)) in list.iter().enumerate() {
        if let Some(h) = &r.infohash {
            match seen.get(h) {
                Some(&j) if list[j].0.seeders.unwrap_or(0) >= r.seeders.unwrap_or(0) => keep[i] = false,
                Some(&j) => {
                    keep[j] = false;
                    seen.insert(h.clone(), i);
                }
                None => {
                    seen.insert(h.clone(), i);
                }
            }
        }
    }
    let mut it = keep.into_iter();
    list.retain(|_| it.next().unwrap_or(true));

    // Which ones Premiumize has.
    let key = crate::debrid::key(&state);
    let hashes: Vec<String> = list.iter().filter_map(|(r, _)| r.infohash.clone()).collect();
    let cached: HashMap<String, bool> = if !key.is_empty() && !hashes.is_empty() {
        match state.debrid.api.cached(&key, &hashes).await {
            Ok(c) => hashes.into_iter().zip(c).collect(),
            Err(e) => {
                tracing::warn!("Premiumize cache check failed: {e}");
                HashMap::new()
            }
        }
    } else {
        HashMap::new()
    };
    let mut out: Vec<Source> = list
        .into_iter()
        .map(|(r, p)| {
            let is_cached = r.infohash.as_ref().and_then(|h| cached.get(h)).copied().unwrap_or(false);
            Source {
                score: release::score(&p, is_cached, r.seeders, r.size, p.pack),
                cached: is_cached,
                resolution: p.resolution,
                source: p.source.clone(),
                codec: p.codec.clone(),
                hdr: p.hdr.clone(),
                audio: p.audio.clone(),
                languages: p.languages.clone(),
                pack: p.pack,
                group: p.group.clone(),
                title: r.title,
                indexer: r.indexer,
                indexer_id: r.indexer_id,
                size: r.size,
                seeders: r.seeders,
                leechers: r.leechers,
                date: r.date,
                magnet: r.magnet,
                download: r.download,
                details: r.details,
                infohash: r.infohash,
            }
        })
        .collect();
    out.sort_by_key(|s| -s.score);
    Ok(Json(SourcesReply { sources: out, errors, searched }))
}

// ---------- Owner: indexer management ----------

fn info(state: &AppState, row: &sqlx::sqlite::SqliteRow) -> IndexerInfo {
    let def = state.indexers.get(&row.get::<String, _>("definition"));
    let saved: HashMap<String, String> = serde_json::from_str(&row.get::<String, _>("settings")).unwrap_or_default();
    let secret = |k: &str| def.as_ref().is_some_and(|d| d.settings.iter().any(|s| s.name == k && s.kind == "password")) || k == "cookie";
    let is_torznab = row.get::<String, _>("definition") == TORZNAB;
    let mut settings: Vec<(String, String)> = saved.into_iter().map(|(k, v)| (k.clone(), if secret(&k) && !v.is_empty() { "set".into() } else { v })).collect();
    settings.sort();
    let site = settings.iter().find(|(k, _)| k == if is_torznab { "url" } else { "sitelink" }).map(|(_, v)| v.clone()).or_else(|| def.as_ref().and_then(|d| d.links.first().cloned())).unwrap_or_default();
    IndexerInfo {
        id: row.get("id"),
        definition: row.get("definition"),
        name: row.get("name"),
        description: def.as_ref().map(|d| d.description.clone()).unwrap_or_default(),
        site,
        enabled: row.get("enabled"),
        priority: row.get("priority"),
        settings,
        last_ok: row.get("last_ok"),
        last_error: row.get("last_error"),
        disabled_until: row.get("disabled_until"),
        missing: def.is_none(),
    }
}

async fn list(State(state): State<AppState>, _: Owner) -> AppResult<Json<Vec<IndexerInfo>>> {
    let rows = sqlx::query("SELECT * FROM indexers ORDER BY priority, name").fetch_all(&state.db).await?;
    Ok(Json(rows.iter().map(|r| info(&state, r)).collect()))
}

async fn catalog(State(state): State<AppState>, _: Owner) -> AppResult<Json<Vec<DefinitionInfo>>> {
    let defs: Vec<Arc<Definition>> = state.indexers.defs.read().unwrap().values().cloned().collect();
    let mut out: Vec<DefinitionInfo> = defs
        .iter()
        .map(|d| DefinitionInfo {
            id: d.id.clone(),
            name: d.name.clone(),
            description: d.description.clone(),
            language: d.language.clone(),
            kind: d.kind.clone(),
            links: d.links.clone(),
            needs_login: d.login.is_some(),
            settings: d
                .settings
                .iter()
                .map(|s| SettingInfo {
                    name: s.name.clone(),
                    label: s.label.clone(),
                    kind: s.kind.clone(),
                    default: filters::scalar(&s.default),
                    options: match &s.options {
                        serde_yaml::Value::Mapping(m) => m.iter().map(|(k, v)| (filters::scalar(k), filters::scalar(v))).collect(),
                        _ => Vec::new(),
                    },
                })
                .collect(),
        })
        .collect();
    out.sort_by_key(|d| d.name.to_lowercase());
    Ok(Json(out))
}

async fn save_settings(state: &AppState, id: Option<i64>, s: &IndexerSave) -> AppResult<String> {
    let def = state.indexers.get(&s.definition).ok_or_else(|| bad("Unknown indexer type."))?;
    let mut merged: HashMap<String, String> = match id {
        Some(id) => serde_json::from_str(&sqlx::query_scalar::<_, String>("SELECT settings FROM indexers WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?).unwrap_or_default(),
        None => HashMap::new(),
    };
    for (k, v) in &s.settings {
        let secret = k == "cookie" || def.settings.iter().any(|x| x.name == *k && x.kind == "password");
        if secret && (v.is_empty() || v == "set") {
            continue; // unchanged
        }
        merged.insert(k.clone(), v.clone());
    }
    Ok(serde_json::to_string(&merged).map_err(anyhow::Error::from)?)
}

async fn create(State(state): State<AppState>, _: Owner, Json(s): Json<IndexerSave>) -> AppResult<Json<i64>> {
    let settings = save_settings(&state, None, &s).await?;
    let name = if s.name.trim().is_empty() { state.indexers.get(&s.definition).map(|d| d.name.clone()).unwrap_or_default() } else { s.name.trim().to_owned() };
    let id: i64 = sqlx::query_scalar("INSERT INTO indexers (definition, name, enabled, priority, settings) VALUES (?, ?, ?, ?, ?) RETURNING id")
        .bind(&s.definition)
        .bind(name)
        .bind(s.enabled)
        .bind(if s.priority == 0 { 25 } else { s.priority })
        .bind(settings)
        .fetch_one(&state.db)
        .await?;
    Ok(Json(id))
}

async fn update(State(state): State<AppState>, _: Owner, Path(id): Path<i64>, Json(s): Json<IndexerSave>) -> AppResult<StatusCode> {
    let settings = save_settings(&state, Some(id), &s).await?;
    sqlx::query("UPDATE indexers SET name = ?, enabled = ?, priority = ?, settings = ?, failures = 0, disabled_until = NULL WHERE id = ?")
        .bind(s.name.trim())
        .bind(s.enabled)
        .bind(s.priority)
        .bind(settings)
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM indexers WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A test search (what the site lists without keywords, like Prowlarr's Test).
async fn test(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<Json<String>> {
    let row = sqlx::query("SELECT * FROM indexers WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let ix = load_any(&state, &row).await.ok_or_else(|| bad("This indexer's definition is gone."))?;
    let http = http(&state)?;
    let q = Query { keywords: String::new(), mode: "search".into(), ..Default::default() };
    let started = Instant::now();
    let r = tokio::time::timeout(Duration::from_secs(40), ix.search(&http, &q)).await;
    let (n, err) = match r {
        Ok(Ok(rows)) => (rows.len(), None),
        Ok(Err(e)) => (0, Some(format!("{e:#}"))),
        Err(_) => (0, Some("took too long".to_owned())),
    };
    record(&state, id, &[q], n, started.elapsed(), err.as_deref()).await;
    match err {
        None => Ok(Json(format!("Works: {n} results in {:.1} s", started.elapsed().as_secs_f64()))),
        Some(e) => Err(bad(format!("{}: {e}", ix.name()))),
    }
}

#[derive(Deserialize)]
struct ImportFrom {
    #[serde(default)]
    from: String,
}

async fn import(State(state): State<AppState>, _: Owner, q: Q<ImportFrom>) -> AppResult<Json<String>> {
    if q.from == "prowlarr" {
        return Ok(Json(import_prowlarr(&state).await.map_err(|e| bad(format!("Couldn't read Prowlarr's indexers: {e:#}")))?));
    }
    let n = import_jackett(&state).await.map_err(|e| bad(format!("Couldn't read Jackett's indexers: {e:#}")))?;
    Ok(Json(if n == 0 { "Nothing new to import from Jackett".into() } else { format!("Imported {n} indexers from Jackett") }))
}

/// Brings across Prowlarr's indexers: its Cardigann ones with their settings, and
/// Torznab feeds (except ones that are just Jackett, which Import from Jackett covers).
pub async fn import_prowlarr(state: &AppState) -> anyhow::Result<String> {
    let db = PathBuf::from(state.settings.text("indexers.prowlarr_dir")).join("prowlarr.db");
    let opts = sqlx::sqlite::SqliteConnectOptions::new().filename(&db).read_only(true).immutable(true);
    let mut conn = sqlx::ConnectOptions::connect(&opts).await?;
    let rows: Vec<(String, String, Option<String>, bool, i64)> = sqlx::query_as("SELECT Name, Implementation, Settings, Enable, Priority FROM Indexers").fetch_all(&mut conn).await?;
    let (mut added, mut jackett, mut unsupported, mut present) = (0, 0, Vec::new(), 0);
    for (name, implementation, settings, enabled, priority) in rows {
        let v: serde_json::Value = settings.as_deref().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
        let str_of = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_owned();
        let (definition, mut map): (String, HashMap<String, String>) = match implementation.as_str() {
            "Cardigann" => {
                let file = str_of("definitionFile");
                let Some(def) = state.indexers.get(&file) else {
                    unsupported.push(name);
                    continue;
                };
                let mut map: HashMap<String, String> = HashMap::new();
                if let Some(extra) = v.get("extraFieldData").and_then(|x| x.as_object()) {
                    for (k, val) in extra {
                        let text = match val {
                            serde_json::Value::String(s) => s.clone(),
                            serde_json::Value::Bool(b) => b.to_string(),
                            serde_json::Value::Number(n) => {
                                // Prowlarr stores selects as option positions.
                                let options = def.settings.iter().find(|s| s.name == *k).and_then(|s| s.options.as_mapping().cloned());
                                match (options, n.as_u64()) {
                                    (Some(o), Some(i)) => o.keys().nth(i as usize).map(filters::scalar).unwrap_or_else(|| n.to_string()),
                                    _ => n.to_string(),
                                }
                            }
                            _ => continue,
                        };
                        map.insert(k.clone(), text);
                    }
                }
                (def.id.clone(), map)
            }
            "Torznab" => {
                let url = format!("{}{}", str_of("baseUrl").trim_end_matches('/'), str_of("apiPath"));
                if url.contains("/api/v2.0/indexers/") {
                    jackett += 1;
                    continue;
                }
                (TORZNAB.to_owned(), HashMap::from([("url".to_owned(), url), ("apikey".to_owned(), str_of("apiKey"))]))
            }
            _ => {
                unsupported.push(name);
                continue;
            }
        };
        if let Some(base) = v.get("baseUrl").and_then(|x| x.as_str()).filter(|b| !b.is_empty() && definition != TORZNAB) {
            map.insert("sitelink".into(), base.to_owned());
        }
        let exists: bool = if definition == TORZNAB {
            sqlx::query_scalar("SELECT COUNT(*) > 0 FROM indexers WHERE definition = ? AND json_extract(settings, '$.url') = ?").bind(&definition).bind(map.get("url")).fetch_one(&state.db).await?
        } else {
            sqlx::query_scalar("SELECT COUNT(*) > 0 FROM indexers WHERE definition = ?").bind(&definition).fetch_one(&state.db).await?
        };
        if exists {
            present += 1;
            continue;
        }
        sqlx::query("INSERT INTO indexers (definition, name, enabled, priority, settings) VALUES (?, ?, ?, ?, ?)")
            .bind(&definition)
            .bind(&name)
            .bind(enabled)
            .bind(priority)
            .bind(serde_json::to_string(&map)?)
            .execute(&state.db)
            .await?;
        added += 1;
    }
    let mut parts = vec![if added == 0 { "Nothing new to import from Prowlarr".to_owned() } else { format!("Imported {added} indexers from Prowlarr") }];
    if present > 0 {
        parts.push(format!("{present} already here"));
    }
    if jackett > 0 {
        parts.push(format!("{jackett} are Jackett's (use Import from Jackett)"));
    }
    if !unsupported.is_empty() {
        parts.push(format!("not supported yet: {}", unsupported.join(", ")));
    }
    Ok(parts.join("; "))
}

async fn sync(State(state): State<AppState>, _: Owner) -> AppResult<Json<String>> {
    Ok(Json(sync_definitions(&state).await.map_err(|e| bad(format!("Couldn't update the definitions: {e:#}")))?))
}

#[derive(Deserialize)]
struct ManualSearch {
    q: String,
    #[serde(default)]
    cat: Option<u32>,
}

/// Search every indexer, unfiltered (the owner's manual search).
async fn manual_search(State(state): State<AppState>, _: Owner, q: Q<ManualSearch>) -> AppResult<Json<SourcesReply>> {
    let query = Query { keywords: q.q.clone(), mode: "search".into(), categories: q.cat.into_iter().collect(), ..Default::default() };
    let (found, errors, searched) = search_all(&state, &[query]).await;
    let mut sources: Vec<Source> = found
        .into_iter()
        .map(|r| {
            let p = release::parse(&r.title);
            Source { score: release::score(&p, false, r.seeders, r.size, p.pack), resolution: p.resolution, source: p.source, codec: p.codec, hdr: p.hdr, audio: p.audio, languages: p.languages, pack: p.pack, group: p.group, title: r.title, indexer: r.indexer, indexer_id: r.indexer_id, size: r.size, seeders: r.seeders, leechers: r.leechers, date: r.date, magnet: r.magnet, download: r.download, details: r.details, infohash: r.infohash, cached: false }
        })
        .collect();
    sources.sort_by_key(|s| -s.seeders.unwrap_or(0));
    Ok(Json(SourcesReply { sources, errors, searched }))
}

/// Turns a source that still points at a details page into a magnet / .torrent link.
pub async fn resolve_source(state: &AppState, s: &SourceRef) -> anyhow::Result<SourceRef> {
    if s.magnet.is_some() {
        return Ok(s.clone());
    }
    let row = sqlx::query("SELECT * FROM indexers WHERE id = ?").bind(s.indexer_id).fetch_optional(&state.db).await?;
    let Some(ix) = (match row { Some(r) => load_indexer(state, &r).await, None => None }) else { return Ok(s.clone()) };
    if ix.def.download.is_none() {
        return Ok(s.clone());
    }
    let r = Release { title: s.title.clone(), download: s.download.clone(), ..Default::default() };
    let r = engine::resolve(&http(state)?, &ix, &r).await?;
    Ok(SourceRef { magnet: r.magnet, download: r.download, infohash: r.infohash, ..s.clone() })
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/sources", get(sources))
        .route("/api/search", get(manual_search))
        .route("/api/indexers", get(list).post(create))
        .route("/api/indexers/definitions", get(catalog))
        .route("/api/indexers/import", post(import))
        .route("/api/indexers/sync", post(sync))
        .route("/api/indexers/{id}", put(update).delete(remove))
        .route("/api/indexers/{id}/test", post(test))
}
