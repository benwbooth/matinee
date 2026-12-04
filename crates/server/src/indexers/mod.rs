//! Matinee's own indexers: Cardigann definitions (Prowlarr's files) run
//! natively, the indexer list imported from Jackett, and the search behind
//! "Stream now / Download" on title and episode pages.

pub mod arrs;
pub mod definition;
pub mod engine;
pub mod feed;
pub mod filters;
pub mod login;
pub mod release;
pub mod template;
pub mod torrentio;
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

/// The loaded definition files, by id, plus each site's request pacing and a
/// short-lived result cache (so several asks for the same thing hit the site once).
#[derive(Clone, Default)]
pub struct Indexers {
    defs: Arc<RwLock<HashMap<String, Arc<Definition>>>>,
    pacers: Arc<std::sync::Mutex<HashMap<i64, Arc<engine::Pacer>>>>,
    cache: Arc<std::sync::Mutex<HashMap<String, (Instant, Vec<Release>)>>>,
    clearances: Arc<std::sync::Mutex<HashMap<i64, Arc<std::sync::Mutex<Option<(String, String)>>>>>>,
}

impl Indexers {
    fn pacer(&self, id: i64, def: &Definition) -> Option<Arc<engine::Pacer>> {
        let delay = def.request_delay.filter(|d| *d > 0.0)?;
        let mut p = self.pacers.lock().unwrap();
        Some(p.entry(id).or_insert_with(|| Arc::new(engine::Pacer::new(Duration::from_secs_f64(delay.min(60.0))))).clone())
    }

    fn clearance(&self, id: i64) -> Arc<std::sync::Mutex<Option<(String, String)>>> {
        self.clearances.lock().unwrap().entry(id).or_default().clone()
    }

    fn cached(&self, key: &str, ttl: Duration) -> Option<Vec<Release>> {
        let mut c = self.cache.lock().unwrap();
        c.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(3600));
        c.get(key).filter(|(at, _)| at.elapsed() < ttl).map(|(_, r)| r.clone())
    }

    fn remember(&self, key: String, r: &[Release]) {
        self.cache.lock().unwrap().insert(key, (Instant::now(), r.to_vec()));
    }

    /// Forget cached results (after an indexer is edited).
    pub fn forget(&self, id: i64) {
        let prefix = format!("{id}|");
        self.cache.lock().unwrap().retain(|k, _| !k.starts_with(&prefix));
    }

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
            seal_existing(&state).await;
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

/// Settings that are secrets (kept encrypted): passwords, cookies, API keys.
fn is_secret(def: Option<&Definition>, k: &str) -> bool {
    matches!(k, "cookie" | "apikey" | "password" | "passkey") || def.is_some_and(|d| d.settings.iter().any(|s| s.name == k && s.kind == "password"))
}

/// Encrypts the secret values of a settings map before it's stored.
fn seal_settings(def: Option<&Definition>, map: &mut HashMap<String, String>) {
    for (k, v) in map.iter_mut() {
        if is_secret(def, k) {
            *v = crate::crypt::seal(v);
        }
    }
}

/// Stored settings, decrypted.
fn open_settings(json: &str) -> HashMap<String, String> {
    let map: HashMap<String, String> = serde_json::from_str(json).unwrap_or_default();
    map.into_iter().map(|(k, v)| (k, crate::crypt::open(&v))).collect()
}

/// Encrypts credentials stored before encryption existed.
pub async fn seal_existing(state: &AppState) {
    let rows: Vec<(i64, String, String, Option<String>)> = sqlx::query_as("SELECT id, definition, settings, session_cookies FROM indexers").fetch_all(&state.db).await.unwrap_or_default();
    for (id, definition, settings, session) in rows {
        let def = state.indexers.get(&definition);
        let mut map: HashMap<String, String> = serde_json::from_str(&settings).unwrap_or_default();
        let before = map.clone();
        seal_settings(def.as_deref(), &mut map);
        let session_sealed = session.as_deref().map(crate::crypt::seal);
        if map != before || session_sealed != session {
            let _ = sqlx::query("UPDATE indexers SET settings = ?, session_cookies = ? WHERE id = ?").bind(serde_json::to_string(&map).unwrap_or_default()).bind(session_sealed).bind(id).execute(&state.db).await;
        }
    }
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
    pub fn def(&self) -> Option<&Definition> {
        match self {
            Ix::Cardigann(i) => Some(&i.def),
            Ix::Torznab(_) => None,
        }
    }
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
    /// Searches, signing in first (and again if the site signed us out).
    pub async fn search(&mut self, state: &AppState, http: &reqwest::Client, q: &Query) -> anyhow::Result<Vec<Release>> {
        match self {
            Ix::Torznab(t) => torznab::search(http, t, q).await,
            Ix::Cardigann(i) => {
                if i.def.signs_in() && i.session.is_none() && i.settings.get("cookie").is_none_or(|c| c.is_empty()) {
                    sign_in(state, i).await?;
                }
                match engine::search(http, i, q).await {
                    Err(e) if e.to_string().contains(engine::SIGNED_OUT) && i.def.signs_in() => {
                        sign_in(state, i).await?;
                        engine::search(http, i, q).await.map_err(|e| if e.to_string().contains(engine::SIGNED_OUT) { anyhow::anyhow!("{} signs Matinee out straight after signing in", i.name) } else { e })
                    }
                    r => r,
                }
            }
        }
    }
}

/// Signs in to a site and keeps its cookies.
pub async fn sign_in(state: &AppState, ix: &mut Indexer) -> anyhow::Result<()> {
    let started = Instant::now();
    let jar = Arc::new(reqwest::cookie::Jar::default());
    let client = jar_client(state, jar.clone())?;
    let r = tokio::time::timeout(Duration::from_secs(60), login::login(&client, &jar, ix)).await.unwrap_or_else(|_| Err(anyhow::anyhow!("signing in took too long")));
    let log = Log { kind: "login", source: "matinee", ..Default::default() };
    match r {
        Ok(cookies) => {
            let _ = sqlx::query("UPDATE indexers SET session_cookies = ?, session_at = ? WHERE id = ?").bind(crate::crypt::seal(&cookies)).bind(Utc::now().to_rfc3339()).bind(ix.id).execute(&state.db).await;
            ix.session = Some(cookies);
            record(state, ix.id, &[], 0, started.elapsed(), None, &log).await;
            Ok(())
        }
        Err(e) => {
            let msg = format!("{e:#}");
            let _ = sqlx::query("UPDATE indexers SET session_cookies = NULL WHERE id = ?").bind(ix.id).execute(&state.db).await;
            record(state, ix.id, &[], 0, started.elapsed(), Some(&msg), &log).await;
            Err(e)
        }
    }
}

async fn load_any(state: &AppState, row: &sqlx::sqlite::SqliteRow) -> Option<Ix> {
    if row.get::<String, _>("definition") == TORZNAB {
        let saved = open_settings(&row.get::<String, _>("settings"));
        return Some(Ix::Torznab(torznab::Torznab {
            id: row.get("id"),
            name: row.get("name"),
            url: saved.get("url").cloned().unwrap_or_default(),
            api_key: saved.get("apikey").cloned().unwrap_or_default(),
        }));
    }
    load_indexer(state, row).await.map(|i| Ix::Cardigann(Box::new(i)))
}

fn proxy_url(state: &AppState) -> anyhow::Result<String> {
    let proxy = state.settings.text("vpn.proxy_url");
    if proxy.is_empty() {
        anyhow::bail!("no VPN proxy set; indexer traffic only goes through the VPN");
    }
    Ok(proxy)
}

/// Everything indexers do goes through the VPN proxy: searches, sign-ins,
/// page reads and .torrent downloads, so torrent sites only ever see the
/// VPN's address. Addresses inside the house (Docker names such as jackett
/// or pia-vpn, localhost, private IPs) go direct: the VPN's DNS can't find
/// them and they never leave the machine.
pub fn vpn_proxy(state: &AppState) -> anyhow::Result<reqwest::Proxy> {
    let proxy = url::Url::parse(&proxy_url(state)?)?;
    Ok(reqwest::Proxy::custom(move |u| (!is_internal(u)).then(|| proxy.clone())))
}

/// A Docker name (no dot), localhost, or a private / link-local address.
pub fn is_internal(u: &url::Url) -> bool {
    match u.host() {
        Some(url::Host::Domain(d)) => !d.contains('.') || d.ends_with(".local") || d.ends_with(".internal") || d == "localhost",
        Some(url::Host::Ipv4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80,
        None => true,
    }
}

/// With its own cookie jar (for signing in), through the VPN.
fn jar_client(state: &AppState, jar: Arc<reqwest::cookie::Jar>) -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder().proxy(vpn_proxy(state)?).user_agent(USER_AGENT).timeout(Duration::from_secs(30)).cookie_provider(jar).build()?)
}

/// Downloading a .torrent file: through the VPN, not following redirects
/// (a download link may end at a magnet). Only used when there's no magnet.
pub fn http_no_redirect(state: &AppState) -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .proxy(vpn_proxy(state)?)
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}

/// An HTTP client for searching torrent sites and reading their pages:
/// through the VPN (refused when no VPN proxy is set).
pub fn http(state: &AppState) -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .proxy(vpn_proxy(state)?)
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
        seal_settings(Some(&def), &mut settings);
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
    let saved = open_settings(&row.get::<String, _>("settings"));
    settings.extend(saved.into_iter().filter(|(_, v)| !v.is_empty()));
    let id: i64 = row.get("id");
    let pace = state.indexers.pacer(id, &def);
    let session = row.try_get::<Option<String>, _>("session_cookies").ok().flatten().map(|s| crate::crypt::open(&s)).filter(|s| !s.is_empty());
    let debug = row.try_get::<bool, _>("debug").unwrap_or(false);
    // FlareSolverr: for every site, or only ones carrying one of its tags.
    let flare_url = state.settings.text("indexers.flaresolverr_url");
    let flare_tags = state.settings.list("indexers.flaresolverr_tags");
    let tags: Vec<String> = row.try_get::<String, _>("tags").ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let flare = (!flare_url.trim().is_empty() && (flare_tags.is_empty() || tags.iter().any(|t| flare_tags.iter().any(|f| f.eq_ignore_ascii_case(t))))).then(|| engine::Flare {
        url: flare_url.trim().to_owned(),
        // FlareSolverr browses through the VPN too, so the Cloudflare
        // clearance it gets belongs to the address the searches come from.
        proxy: state.settings.text("vpn.proxy_url"),
        timeout_ms: (state.settings.number("indexers.flaresolverr_timeout").clamp(10, 180) * 1000) as u64,
    });
    Some(Indexer { id, name: row.get("name"), def: (*def).clone(), settings, session, pace, debug, flare, clearance: state.indexers.clearance(id) })
}

/// Why a search runs: decides which indexers take part (their RSS /
/// automatic / interactive switches).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purpose {
    Interactive,
    Automatic,
    Rss,
}

/// How a search runs.
#[derive(Clone, Copy)]
pub struct SearchOpts<'a> {
    pub purpose: Purpose,
    /// Who asked: stream, manual, sonarr, radarr, sportarr, torznab ...
    pub source: &'a str,
    /// Only these indexers (None: every one that fits).
    pub only: Option<&'a [i64]>,
}

impl Default for SearchOpts<'_> {
    fn default() -> Self {
        SearchOpts { purpose: Purpose::Interactive, source: "matinee", only: None }
    }
}

/// What a history line records besides the query.
#[derive(Default, Clone)]
pub struct Log<'a> {
    pub kind: &'a str,
    pub source: &'a str,
    pub title: Option<String>,
}

fn unit_start(unit: &str) -> String {
    (Utc::now() - if unit == "hour" { TimeDelta::hours(1) } else { TimeDelta::days(1) }).to_rfc3339()
}

/// Has the indexer used up its query (or grab) allowance for the period?
pub async fn over_limit(state: &AppState, row: &sqlx::sqlite::SqliteRow, grabs: bool) -> Option<String> {
    let limit: Option<i64> = row.try_get(if grabs { "grab_limit" } else { "query_limit" }).ok().flatten().filter(|l: &i64| *l > 0);
    let limit = limit?;
    let unit: String = row.try_get("limit_unit").unwrap_or_else(|_| "day".into());
    let kinds = if grabs { "('grab')" } else { "('search', 'rss')" };
    let used: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM indexer_queries WHERE indexer_id = ? AND kind IN {kinds} AND at > ?"))
        .bind(row.get::<i64, _>("id"))
        .bind(unit_start(&unit))
        .fetch_one(&state.db)
        .await
        .unwrap_or(0);
    (used >= limit).then(|| format!("used its {limit} {} a {unit}", if grabs { "downloads" } else { "searches" }))
}

/// How long an interactive search waits for the indexers before answering
/// with what it has (the rest finish in the background, into the cache).
const INTERACTIVE_WAIT: Duration = Duration::from_secs(25);

/// Searches every enabled indexer at once (Stream now and the like).
pub async fn search_all(state: &AppState, queries: &[Query]) -> (Vec<Release>, Vec<(String, String)>, Vec<String>) {
    search_with(state, queries, SearchOpts { source: "stream", ..Default::default() }).await
}

/// Searches the indexers that fit: switched on for this purpose, not resting
/// after failures, under their limits, and carrying the wanted categories
/// (TV searches skip movie-only and ROM sites). Results are cached briefly.
pub async fn search_with(state: &AppState, queries: &[Query], opts: SearchOpts<'_>) -> (Vec<Release>, Vec<(String, String)>, Vec<String>) {
    let now = Utc::now().to_rfc3339();
    let flag = match opts.purpose {
        Purpose::Interactive => "interactive",
        Purpose::Automatic => "auto_search",
        Purpose::Rss => "rss",
    };
    let rows = sqlx::query(&format!("SELECT * FROM indexers WHERE enabled = 1 AND {flag} = 1 AND (disabled_until IS NULL OR disabled_until < ?) ORDER BY priority, id"))
        .bind(&now)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    let http = match http(state) {
        Ok(h) => h,
        Err(e) => return (Vec::new(), vec![("HTTP".into(), e.to_string())], Vec::new()),
    };
    let wanted: Vec<u32> = {
        let mut w: Vec<u32> = queries.iter().flat_map(|q| q.categories.iter().map(|c| c / 1000 * 1000)).collect();
        w.sort();
        w.dedup();
        w
    };
    let ttl = Duration::from_secs(60 * state.settings.number("indexers.cache_minutes").clamp(0, 240) as u64);
    let ttl = if opts.purpose == Purpose::Rss { ttl.min(Duration::from_secs(600)) } else { ttl };
    let mut jobs = Vec::new();
    let mut searched = Vec::new();
    let mut errors = Vec::new();
    for row in &rows {
        let id: i64 = row.get("id");
        if opts.only.is_some_and(|o| !o.contains(&id)) {
            continue;
        }
        let Some(mut ix) = load_any(state, row).await else { continue };
        if !wanted.is_empty()
            && let Some(d) = ix.def() {
                let has = d.top_categories();
                if !has.is_empty() && !wanted.iter().any(|w| has.contains(w)) {
                    continue;
                }
            }
        if let Some(why) = over_limit(state, row, false).await {
            errors.push((ix.name(), why));
            continue;
        }
        let min_seeders: i64 = row.try_get("min_seeders").unwrap_or(0);
        searched.push(ix.name());
        let (http, state, queries, source) = (http.clone(), state.clone(), queries.to_vec(), opts.source.to_owned());
        let kind = if opts.purpose == Purpose::Rss { "rss" } else { "search" };
        let name = ix.name();
        jobs.push((name, tokio::spawn(async move {
            let started = Instant::now();
            let mut found = Vec::new();
            let mut error = None;
            let mut asked = Vec::new();
            for q in &queries {
                let key = format!("{id}|{}", serde_json::to_string(q).unwrap_or_default());
                if !ttl.is_zero() && let Some(hit) = state.indexers.cached(&key, ttl) {
                    found.extend(hit);
                    continue;
                }
                asked.push(q.clone());
                match tokio::time::timeout(Duration::from_secs(40), ix.search(&state, &http, q)).await {
                    Ok(Ok(r)) => {
                        state.indexers.remember(key, &r);
                        found.extend(r);
                    }
                    Ok(Err(e)) => error = Some(format!("{e:#}")),
                    Err(_) => error = Some("took too long".into()),
                }
            }
            if !asked.is_empty() {
                record(&state, ix.id(), &asked, found.len(), started.elapsed(), error.as_deref().filter(|_| found.is_empty()), &Log { kind, source: &source, title: None }).await;
            }
            // Matinee's own searches apply the minimum; the apps reading the
            // feeds apply their own (as with Prowlarr), so those get everything.
            if !matches!(source.as_str(), "sonarr" | "radarr" | "sportarr" | "torznab") {
                found.retain(|r| r.seeders.is_none_or(|s| s >= min_seeders));
            }
            (found, error)
        })));
    }
    // Someone is waiting on an interactive search (Stream, the Search page):
    // answer with what's in by then. A slow site keeps searching in the
    // background and its results are cached, so searching again has them.
    let deadline = (opts.purpose == Purpose::Interactive).then(|| tokio::time::Instant::now() + INTERACTIVE_WAIT);
    let mut releases = Vec::new();
    for (name, mut j) in jobs {
        let done = match deadline {
            Some(d) => match tokio::time::timeout_at(d, &mut j).await {
                Ok(r) => r,
                Err(_) => {
                    errors.push((name, "still searching (slow to answer); search again in a minute for its results".into()));
                    continue;
                }
            },
            None => j.await,
        };
        if let Ok((found, err)) = done {
            if found.is_empty()
                && let Some(e) = err {
                    errors.push((name, e));
                }
            releases.extend(found);
        }
    }
    (releases, errors, searched)
}

fn params_of(queries: &[Query]) -> String {
    let list: Vec<serde_json::Value> = queries
        .iter()
        .map(|q| {
            let mut m = serde_json::Map::new();
            m.insert("mode".into(), q.mode.clone().into());
            if !q.keywords.is_empty() {
                m.insert("q".into(), q.keywords.clone().into());
            }
            for (k, v) in [("season", q.season), ("ep", q.episode), ("tvdbid", q.tvdb), ("tmdbid", q.tmdb), ("year", q.year)] {
                if let Some(v) = v {
                    m.insert(k.into(), v.into());
                }
            }
            if let Some(i) = &q.imdb {
                m.insert("imdbid".into(), i.clone().into());
            }
            if !q.categories.is_empty() {
                m.insert("cat".into(), q.categories.clone().into());
            }
            serde_json::Value::Object(m)
        })
        .collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}

/// Logs a search (or test, grab, sign-in) and updates the indexer's health:
/// backing off after repeated failures, except when the VPN itself is down.
pub async fn record(state: &AppState, id: i64, queries: &[Query], results: usize, took: Duration, error: Option<&str>, log: &Log<'_>) {
    let q = queries.iter().map(engine::keywords_for).collect::<Vec<_>>().join(" | ");
    let _ = sqlx::query("INSERT INTO indexer_queries (indexer_id, query, results, ms, error, kind, source, params, title) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(id)
        .bind(&q)
        .bind(results as i64)
        .bind(took.as_millis() as i64)
        .bind(error)
        .bind(if log.kind.is_empty() { "search" } else { log.kind })
        .bind(log.source)
        .bind(params_of(queries))
        .bind(&log.title)
        .execute(&state.db)
        .await;
    let now = Utc::now();
    match error {
        None => {
            let _ = sqlx::query("UPDATE indexers SET last_ok = ?, last_error = NULL, failures = 0, disabled_until = NULL, failing_since = NULL, long_fail_told = 0 WHERE id = ?").bind(now.to_rfc3339()).bind(id).execute(&state.db).await;
        }
        Some(e) => {
            // The VPN being down isn't the site's fault: don't rest the indexer for it.
            if e.contains("can't reach") && !crate::health::proxy_works(state).await {
                let _ = sqlx::query("UPDATE indexers SET last_error = ? WHERE id = ?").bind(format!("{e} (the VPN proxy isn't working)")).bind(id).execute(&state.db).await;
                return;
            }
            let failures: i64 = sqlx::query_scalar("UPDATE indexers SET failures = failures + 1, last_error = ?, failing_since = COALESCE(failing_since, ?) WHERE id = ? RETURNING failures")
                .bind(e)
                .bind(now.to_rfc3339())
                .bind(id)
                .fetch_one(&state.db)
                .await
                .unwrap_or(1);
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
pub fn title_names(title: &str, original: Option<&str>, year: Option<i64>) -> Vec<String> {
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
pub fn search_words(title: &str) -> String {
    let paren = regex::Regex::new(r"\s*\((\d{4}|[A-Z]{2})\)\s*$").unwrap();
    let t = paren.replace(title, "").replace(['\'', '’'], "");
    t.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Deserialize)]
struct SourcesQuery {
    title_id: Option<i64>,
    episode_id: Option<i64>,
    /// A new search, not the one kept from the last few minutes (Search Again).
    #[serde(default)]
    fresh: bool,
    /// phone or computer: leave out releases over that device's size limit
    /// and put its preferred quality first (Server Settings › Streams).
    device: Option<String>,
    /// Show the ones over the size limit too.
    #[serde(default)]
    all: bool,
}

/// What to search for one movie or episode, and how to tell its releases.
#[derive(Clone)]
struct Plan {
    queries: Vec<Query>,
    names: Vec<String>,
    year: Option<i64>,
    season: Option<i64>,
    episode: Option<i64>,
    absolute: Option<i64>,
    anime: bool,
    imdb: Option<String>,
    /// Every episode of the asked-for season has aired, so a pack of it is
    /// whole (otherwise it only holds what's out so far).
    season_done: bool,
}

async fn plan(state: &AppState, q: &SourcesQuery) -> AppResult<Plan> {
    let (title_id, season, episode, absolute) = match (q.episode_id, q.title_id) {
        (Some(e), _) => {
            let r = sqlx::query("SELECT title_id, season, number, absolute FROM episodes WHERE id = ?").bind(e).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
            (r.get::<i64, _>("title_id"), Some(r.get::<i64, _>("season")), Some(r.get::<i64, _>("number")), r.get::<Option<i64>, _>("absolute"))
        }
        (None, Some(t)) => (t, None, None, None),
        _ => return Err(bad("Say which title or episode.")),
    };
    let t = sqlx::query("SELECT kind, title, original_title, year, series_type FROM titles WHERE id = ?").bind(title_id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let anime = t.get::<String, _>("series_type") == "anime";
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
        let cats = if anime { vec![5000, 5070] } else { vec![5000] };
        let base = Query { keywords: words.clone(), mode: "tv-search".into(), imdb: id_of("imdb"), tvdb: id_of("tvdb").and_then(|v| v.parse().ok()), categories: cats, ..Default::default() };
        // Anime sites name episodes by their absolute number ("Title - 105").
        if let Some(a) = absolute.filter(|_| anime) {
            queries.push(Query { keywords: format!("{words} {a:02}"), mode: "search".into(), categories: vec![5070, 5000], ..Default::default() });
        }
        // The episode itself, and its season pack.
        queries.push(Query { season, episode, ..base.clone() });
        if season.is_some() {
            queries.push(Query { season, episode: None, ..base });
        }
    }
    let names = title_names(&title, original.as_deref(), year);
    let season_done = match (season, episode) {
        (Some(s), Some(_)) => {
            let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
            let pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM episodes WHERE title_id = ? AND season = ? AND (COALESCE(air_date_utc, air_date) IS NULL OR COALESCE(air_date_utc, air_date) > ?)")
                .bind(title_id)
                .bind(s)
                .bind(&now)
                .fetch_one(&state.db)
                .await?;
            pending == 0
        }
        _ => true,
    };
    Ok(Plan { queries, names, year, season, episode, absolute, anime, imdb: id_of("imdb"), season_done })
}

/// Matches, de-duplicates, completes (magnets from detail pages), checks
/// against Premiumize's cache and ranks what the searches found.
async fn finish(state: &AppState, p: &Plan, found: Vec<Release>) -> AppResult<Vec<Source>> {
    let (names, year, season, episode, absolute, anime) = (&p.names, p.year, p.season, p.episode, p.absolute, p.anime);

    // Keep what matches; one entry per torrent (the best-seeded copy).
    let mut by_key: HashMap<String, (Release, release::Parsed)> = HashMap::new();
    for r in found {
        let p = release::parse(&r.title);
        if !release::matches_anime(&p, names, year, season, episode, absolute.filter(|_| anime)) {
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
    let http = http(state).ok();
    if let Some(http) = &http {
        let mut jobs = Vec::new();
        for (i, (r, _)) in list.iter().enumerate().filter(|(_, (r, _))| r.needs_resolve).take(20) {
            let row = sqlx::query("SELECT * FROM indexers WHERE id = ?").bind(r.indexer_id).fetch_optional(&state.db).await?;
            if let Some(ix) = match row { Some(row) => load_indexer(state, &row).await, None => None } {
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
    let key = crate::debrid::key(state);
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
    // Asked for one episode: a season pack only counts if that episode is in
    // it. Premiumize lists the files of packs it has; a pack it doesn't have
    // can only be trusted once the whole season has aired (a pack of a season
    // still airing holds just the episodes out so far).
    if let (Some(season), Some(episode)) = (season, episode) {
        let mut checks = Vec::new();
        for (i, (r, p)) in list.iter().enumerate() {
            let has = r.infohash.as_ref().and_then(|h| cached.get(h)).copied().unwrap_or(false);
            if !p.pack || !has || checks.len() >= 24 {
                continue;
            }
            let Some(link) = r.magnet.clone().or_else(|| r.infohash.as_ref().map(|h| format!("magnet:?xt=urn:btih:{h}"))) else { continue };
            let (state, key) = (state.clone(), key.clone());
            checks.push((i, tokio::spawn(async move { tokio::time::timeout(Duration::from_secs(12), state.debrid.api.directdl(&key, &link)).await })));
        }
        let mut contains: HashMap<usize, bool> = HashMap::new();
        for (i, j) in checks {
            if let Ok(Ok(Ok(files))) = j.await {
                let numbers: Vec<(i64, i64)> = files.iter().filter_map(|f| crate::library::scan::episode_number(f.path.rsplit('/').next().unwrap_or(&f.path))).collect();
                // Files named some other way: fall back to the season rule.
                if !numbers.is_empty() {
                    contains.insert(i, numbers.contains(&(season, episode)));
                }
            }
        }
        let mut i = 0;
        list.retain(|(_, rp)| {
            let keep = !rp.pack || contains.get(&i).copied().unwrap_or(p.season_done);
            i += 1;
            keep
        });
    }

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
                categories: r.categories,
                verdict: None,
            }
        })
        .collect();
    out.sort_by_key(|s| -s.score);
    Ok(out)
}

/// A release search running in the background: Torrentio's answer first
/// (about a second), then the indexers' merged in. Kept 10 minutes after it
/// finishes, so opening a title (which starts one) makes Stream instant.
#[derive(Default)]
struct Search {
    reply: std::sync::Mutex<SourcesReply>,
    finished: std::sync::Mutex<Option<Instant>>,
    changed: tokio::sync::Notify,
}

static SEARCHES: std::sync::LazyLock<std::sync::Mutex<HashMap<String, Arc<Search>>>> = std::sync::LazyLock::new(Default::default);

fn start_search(state: &AppState, key: &str, p: Plan) -> Arc<Search> {
    let mut all = SEARCHES.lock().unwrap();
    all.retain(|_, s| s.finished.lock().unwrap().is_none_or(|t| t.elapsed() < Duration::from_secs(600)));
    if let Some(s) = all.get(key) {
        return s.clone();
    }
    let job = Arc::new(Search::default());
    all.insert(key.to_owned(), job.clone());
    let (state, j) = (state.clone(), job.clone());
    tokio::spawn(async move {
        let publish = |sources: Vec<Source>, errors: Vec<(String, String)>, searched: Vec<String>, done: bool| {
            *j.reply.lock().unwrap() = SourcesReply { sources, errors, searched, done, ..Default::default() };
            if done {
                *j.finished.lock().unwrap() = Some(Instant::now());
            }
            j.changed.notify_waiters();
        };
        // Torrentio first: an index, not a live search.
        let ep = p.season.zip(p.episode);
        let quick = match p.imdb.as_deref() {
            Some(imdb) => match torrentio::search(&state, imdb, ep).await {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!("torrentio: {e:#}");
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        if !quick.is_empty() {
            if let Ok(list) = finish(&state, &p, quick.clone()).await {
                publish(list, Vec::new(), vec!["Torrentio".into()], false);
            }
        }
        let (mut found, errors, mut searched) = search_all(&state, &p.queries).await;
        if !quick.is_empty() {
            searched.insert(0, "Torrentio".into());
        }
        found.extend(quick);
        match finish(&state, &p, found).await {
            Ok(list) => publish(list, errors, searched, true),
            Err(e) => publish(Vec::new(), vec![("Matinee".into(), format!("{e:?}"))], searched, true),
        }
    });
    job
}

/// Releases for a movie or an episode, matched, checked against Premiumize's
/// cache, ranked. Answers with what's found so far (`done` false while the
/// indexers are still searching: ask again); the first call waits up to
/// 2.5 s for Torrentio's quick answer.
async fn sources(State(state): State<AppState>, user: User, q: Q<SourcesQuery>) -> AppResult<Json<SourcesReply>> {
    if matches!(user.role, Role::Kid | Role::Guest) {
        return Err(AppError::Forbidden);
    }
    let key = format!("{:?}:{:?}", q.title_id, q.episode_id);
    if q.fresh {
        let mut all = SEARCHES.lock().unwrap();
        if all.get(&key).is_some_and(|j| j.finished.lock().unwrap().is_some()) {
            all.remove(&key);
        }
    }
    let existing = SEARCHES.lock().unwrap().get(&key).cloned();
    let job = match existing {
        Some(j) => j,
        None => {
            let p = plan(&state, &q).await?;
            start_search(&state, &key, p)
        }
    };
    let ready = |j: &Search| j.finished.lock().unwrap().is_some() || !j.reply.lock().unwrap().sources.is_empty();
    if !ready(&job) {
        let wait = job.changed.notified();
        if !ready(&job) {
            let _ = tokio::time::timeout(Duration::from_millis(2500), wait).await;
        }
    }
    let reply = job.reply.lock().unwrap().clone();
    let mut reply = fit_device(&state, reply, q.device.as_deref(), q.all);
    judge(&state, q.title_id, q.episode_id, &mut reply.sources).await;
    Ok(Json(reply))
}

/// Matinee's verdict on each release for this title's profile, as Sonarr's
/// interactive search shows it.
async fn judge(state: &AppState, title_id: Option<i64>, episode_id: Option<i64>, sources: &mut [Source]) {
    let Ok(cat) = crate::acquire::catalog::load(state).await else { return };
    let tid = match (title_id, episode_id) {
        (Some(t), _) => t,
        (None, Some(e)) => match cat.episodes.get(&e) { Some(ep) => ep.title_id, None => return },
        _ => return,
    };
    let Some(t) = cat.titles.get(&tid) else { return };
    let Some(profile) = cat.profile(t) else { return };
    let runtime = episode_id.and_then(|e| cat.episodes.get(&e)).and_then(|e| e.runtime).or(t.runtime);
    for s in sources.iter_mut() {
        let c = crate::acquire::engine::Candidate {
            title: s.title.clone(),
            size: s.size,
            kind: if t.kind == "movie" { "movie".into() } else { "series".into() },
            runtime,
            episodes: episode_id.map(|_| 1),
            cached: s.cached,
            seeders: s.seeders,
            ..Default::default()
        };
        s.verdict = Some(crate::acquire::engine::decide(&cat.rules, profile, &c, None));
    }
}

/// Streams for one device: the ones over its size limit left out (counted in
/// `hidden`), then Instant ones (Premiumize has them) first, the preferred
/// quality before lower ones, higher ones after; otherwise the usual ranking.
fn fit_device(state: &AppState, mut reply: SourcesReply, device: Option<&str>, all: bool) -> SourcesReply {
    let prefix = match device {
        Some("phone") => "streams.phone",
        Some("computer") => "streams.computer",
        _ => return reply,
    };
    let max_gb = state.settings.number(&format!("{prefix}_max_gb"));
    let want: u32 = state.settings.text(&format!("{prefix}_quality")).parse().unwrap_or(1080);
    if max_gb > 0 {
        reply.max_gb = Some(max_gb as f64);
        if !all {
            let limit = max_gb as u64 * 1_000_000_000;
            let before = reply.sources.len();
            reply.sources.retain(|s| s.size == 0 || s.size <= limit);
            reply.hidden = before - reply.sources.len();
        }
    }
    reply.sources.sort_by_key(|s| (!s.cached, quality_rank(s.resolution, want)));
    reply
}

/// 0: the quality wanted; 1: lower but watchable (720p and up), best first;
/// 2: higher; 3: unknown or below 720p.
fn quality_rank(res: u32, want: u32) -> (u8, u32) {
    match res {
        r if r == want => (0, 0),
        r if r >= 720 && r < want => (1, want - r),
        r if r > want => (2, r - want),
        _ => (3, 0),
    }
}

// ---------- Owner: indexer management ----------

fn options_of(row: &sqlx::sqlite::SqliteRow) -> IndexerOptions {
    let d = IndexerOptions::default();
    IndexerOptions {
        rss: row.try_get("rss").unwrap_or(d.rss),
        auto_search: row.try_get("auto_search").unwrap_or(d.auto_search),
        interactive: row.try_get("interactive").unwrap_or(d.interactive),
        min_seeders: row.try_get("min_seeders").unwrap_or(d.min_seeders),
        seed_ratio: row.try_get("seed_ratio").ok().flatten(),
        seed_time: row.try_get("seed_time").ok().flatten(),
        pack_seed_time: row.try_get("pack_seed_time").ok().flatten(),
        query_limit: row.try_get("query_limit").ok().flatten(),
        grab_limit: row.try_get("grab_limit").ok().flatten(),
        limit_unit: row.try_get("limit_unit").unwrap_or(d.limit_unit),
        prefer_magnet: row.try_get("prefer_magnet").unwrap_or(d.prefer_magnet),
        tags: row.try_get::<String, _>("tags").ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
        debug: row.try_get("debug").unwrap_or(false),
    }
}

async fn save_options(state: &AppState, id: i64, o: &IndexerOptions) -> AppResult<()> {
    let tags: Vec<String> = o.tags.iter().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect();
    for t in &tags {
        if !t.chars().all(|c| c.is_ascii_alphanumeric() || "-._~ ".contains(c)) {
            return Err(bad(format!("Tag \"{t}\": use letters, numbers, spaces and - . _ ~")));
        }
    }
    sqlx::query(
        "UPDATE indexers SET rss = ?, auto_search = ?, interactive = ?, min_seeders = ?, seed_ratio = ?, seed_time = ?, pack_seed_time = ?,
         query_limit = ?, grab_limit = ?, limit_unit = ?, prefer_magnet = ?, tags = ?, debug = ? WHERE id = ?",
    )
    .bind(o.rss)
    .bind(o.auto_search)
    .bind(o.interactive)
    .bind(o.min_seeders.max(0))
    .bind(o.seed_ratio.filter(|r| *r > 0.0))
    .bind(o.seed_time.filter(|t| *t > 0))
    .bind(o.pack_seed_time.filter(|t| *t > 0))
    .bind(o.query_limit.filter(|l| *l > 0))
    .bind(o.grab_limit.filter(|l| *l > 0))
    .bind(if o.limit_unit == "hour" { "hour" } else { "day" })
    .bind(o.prefer_magnet)
    .bind(serde_json::to_string(&tags).map_err(anyhow::Error::from)?)
    .bind(o.debug)
    .bind(id)
    .execute(&state.db)
    .await?;
    // New tags join the one tag list.
    for t in &tags {
        let _ = sqlx::query("INSERT OR IGNORE INTO tags (name, created_at) VALUES (?, ?)").bind(t).bind(Utc::now().to_rfc3339()).execute(&state.db).await;
    }
    Ok(())
}

/// The key other apps put in their Torznab address (made on first use).
pub fn feed_key(state: &AppState) -> String {
    let path = state.config.data_dir.join("feed.key");
    if let Ok(k) = std::fs::read_to_string(&path)
        && k.trim().len() >= 24 {
            return k.trim().to_owned();
        }
    let k = crate::auth::new_token()[..32].to_lowercase();
    let _ = std::fs::write(&path, &k);
    k
}

async fn feed_key_api(State(state): State<AppState>, _: Owner) -> Json<String> {
    Json(feed_key(&state))
}

pub fn feed_base(state: &AppState) -> String {
    state.settings.text("indexers.feed_base").trim_end_matches('/').to_owned()
}

fn info(state: &AppState, row: &sqlx::sqlite::SqliteRow) -> IndexerInfo {
    let def = state.indexers.get(&row.get::<String, _>("definition"));
    let saved: HashMap<String, String> = serde_json::from_str(&row.get::<String, _>("settings")).unwrap_or_default();
    let secret = |k: &str| def.as_ref().is_some_and(|d| d.settings.iter().any(|s| s.name == k && s.kind == "password")) || k == "cookie" || k == "apikey";
    let is_torznab = row.get::<String, _>("definition") == TORZNAB;
    let mut settings: Vec<(String, String)> = saved.into_iter().map(|(k, v)| (k.clone(), if secret(&k) && !v.is_empty() { "set".into() } else { v })).collect();
    settings.sort();
    let site = settings.iter().find(|(k, _)| k == if is_torznab { "url" } else { "sitelink" }).map(|(_, v)| v.clone()).filter(|v| !v.is_empty()).or_else(|| def.as_ref().and_then(|d| d.links.first().cloned())).unwrap_or_default();
    let id: i64 = row.get("id");
    IndexerInfo {
        id,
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
        kind: def.as_ref().map(|d| d.kind.clone()).unwrap_or_default(),
        language: def.as_ref().map(|d| d.language.clone()).unwrap_or_default(),
        links: def.as_ref().map(|d| d.links.iter().chain(d.legacylinks.iter()).cloned().collect()).unwrap_or_default(),
        categories: def.as_ref().map(|d| d.top_categories()).unwrap_or_default(),
        options: options_of(row),
        signed_in_at: row.try_get::<Option<String>, _>("session_at").ok().flatten().filter(|_| row.try_get::<Option<String>, _>("session_cookies").ok().flatten().is_some()),
        has_login: def.as_ref().is_some_and(|d| d.signs_in()),
        failing_since: row.try_get("failing_since").ok().flatten(),
        feed_url: format!("{}/torznab/{id}/api", feed_base(state)),
    }
}

async fn list(State(state): State<AppState>, _: Owner) -> AppResult<Json<Vec<IndexerInfo>>> {
    let rows = sqlx::query("SELECT * FROM indexers ORDER BY priority, name").fetch_all(&state.db).await?;
    Ok(Json(rows.iter().map(|r| info(&state, r)).collect()))
}

async fn catalog(State(state): State<AppState>, _: Owner) -> AppResult<Json<Vec<DefinitionInfo>>> {
    let defs: Vec<Arc<Definition>> = state.indexers.defs.read().unwrap().values().cloned().collect();
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<DefinitionInfo> = defs
        .iter()
        .filter(|d| seen.insert(d.id.clone()))
        .map(|d| DefinitionInfo {
            id: d.id.clone(),
            name: d.name.clone(),
            description: d.description.clone(),
            language: d.language.clone(),
            kind: d.kind.clone(),
            links: d.links.clone(),
            legacylinks: d.legacylinks.clone(),
            categories: d.top_categories(),
            needs_login: d.login.is_some() && !d.signs_in(),
            has_login: d.signs_in(),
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
        let secret = is_secret(Some(&def), k);
        if secret && (v.is_empty() || v == "set") {
            continue; // unchanged
        }
        merged.insert(k.clone(), if secret { crate::crypt::seal(v) } else { v.clone() });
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
        .bind(if s.priority == 0 { 25 } else { s.priority.clamp(1, 50) })
        .bind(settings)
        .fetch_one(&state.db)
        .await?;
    if let Some(o) = &s.options {
        save_options(&state, id, o).await?;
    }
    Ok(Json(id))
}

async fn update(State(state): State<AppState>, _: Owner, Path(id): Path<i64>, Json(s): Json<IndexerSave>) -> AppResult<StatusCode> {
    let settings = save_settings(&state, Some(id), &s).await?;
    // New credentials or a new address: sign in again.
    let before: String = sqlx::query_scalar("SELECT settings FROM indexers WHERE id = ?").bind(id).fetch_one(&state.db).await?;
    let relogin = before != settings;
    sqlx::query("UPDATE indexers SET name = ?, enabled = ?, priority = ?, settings = ?, failures = 0, disabled_until = NULL, session_cookies = CASE WHEN ? THEN NULL ELSE session_cookies END WHERE id = ?")
        .bind(s.name.trim())
        .bind(s.enabled)
        .bind(s.priority.clamp(1, 50))
        .bind(settings)
        .bind(relogin)
        .bind(id)
        .execute(&state.db)
        .await?;
    if let Some(o) = &s.options {
        save_options(&state, id, o).await?;
    }
    state.indexers.forget(id);
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM indexers WHERE id = ?").bind(id).execute(&state.db).await?;
    state.indexers.forget(id);
    Ok(StatusCode::NO_CONTENT)
}

/// Ends the rest after failures now.
async fn retry(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("UPDATE indexers SET failures = 0, disabled_until = NULL WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A test search (what the site lists without keywords, like Prowlarr's Test).
pub async fn test_one(state: &AppState, id: i64) -> Result<String, String> {
    let row = sqlx::query("SELECT * FROM indexers WHERE id = ?").bind(id).fetch_optional(&state.db).await.map_err(|e| e.to_string())?.ok_or("gone")?;
    let mut ix = load_any(state, &row).await.ok_or("This indexer's definition is gone.")?;
    let http = http(state).map_err(|e| e.to_string())?;
    let q = Query { keywords: String::new(), mode: "search".into(), ..Default::default() };
    let started = Instant::now();
    let r = tokio::time::timeout(Duration::from_secs(60), ix.search(state, &http, &q)).await;
    let (n, err) = match r {
        Ok(Ok(rows)) => (rows.len(), None),
        Ok(Err(e)) => (0, Some(format!("{e:#}"))),
        Err(_) => (0, Some("took too long".to_owned())),
    };
    record(state, id, std::slice::from_ref(&q), n, started.elapsed(), err.as_deref(), &Log { kind: "test", source: "manual", title: None }).await;
    match err {
        None if n == 0 => Err("answered, but listed nothing".into()),
        None => Ok(format!("Works: {n} results in {:.1} s", started.elapsed().as_secs_f64())),
        Some(e) => Err(e),
    }
}

async fn test(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<Json<String>> {
    let name: String = sqlx::query_scalar("SELECT name FROM indexers WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    test_one(&state, id).await.map(Json).map_err(|e| bad(format!("{name}: {e}")))
}

/// Tests every switched-on indexer at once: (id, worked, message).
async fn test_all(State(state): State<AppState>, _: Owner) -> AppResult<Json<Vec<(i64, bool, String)>>> {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM indexers WHERE enabled = 1").fetch_all(&state.db).await?;
    let jobs: Vec<_> = ids
        .into_iter()
        .map(|id| {
            let state = state.clone();
            tokio::spawn(async move { (id, test_one(&state, id).await) })
        })
        .collect();
    let mut out = Vec::new();
    for j in jobs {
        if let Ok((id, r)) = j.await {
            out.push(match r {
                Ok(m) => (id, true, m),
                Err(e) => (id, false, e),
            });
        }
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct StatsQuery {
    #[serde(default = "thirty")]
    days: i64,
}

fn thirty() -> i64 {
    30
}

/// Per-indexer numbers (Prowlarr's Stats page): queries, failures, grabs, speed.
async fn stats(State(state): State<AppState>, _: Owner, q: Q<StatsQuery>) -> AppResult<Json<Vec<IndexerStats>>> {
    let since = (Utc::now() - TimeDelta::days(q.days.clamp(1, 365))).to_rfc3339();
    let rows = sqlx::query(
        "SELECT i.id, i.name,
            SUM(q.kind IN ('search', 'rss', 'test')) AS queries,
            SUM(q.kind IN ('search', 'rss', 'test') AND q.error IS NOT NULL) AS failed,
            SUM(q.kind = 'rss') AS rss,
            SUM(q.kind = 'grab') AS grabs,
            SUM(q.kind = 'grab' AND q.error IS NOT NULL) AS failed_grabs,
            CAST(AVG(CASE WHEN q.kind IN ('search', 'rss', 'test') AND q.error IS NULL THEN q.ms END) AS INTEGER) AS avg_ms,
            SUM(CASE WHEN q.kind IN ('search', 'rss') THEN q.results ELSE 0 END) AS results
         FROM indexers i LEFT JOIN indexer_queries q ON q.indexer_id = i.id AND q.at > ?
         GROUP BY i.id ORDER BY i.name",
    )
    .bind(&since)
    .fetch_all(&state.db)
    .await?;
    let sources: Vec<(i64, String, i64)> = sqlx::query_as("SELECT indexer_id, source, COUNT(*) FROM indexer_queries WHERE at > ? AND kind IN ('search', 'rss') GROUP BY indexer_id, source")
        .bind(&since)
        .fetch_all(&state.db)
        .await?;
    Ok(Json(
        rows.iter()
            .map(|r| {
                let id: i64 = r.get("id");
                IndexerStats {
                    indexer_id: id,
                    name: r.get("name"),
                    queries: r.try_get::<Option<i64>, _>("queries").ok().flatten().unwrap_or(0),
                    failed: r.try_get::<Option<i64>, _>("failed").ok().flatten().unwrap_or(0),
                    rss: r.try_get::<Option<i64>, _>("rss").ok().flatten().unwrap_or(0),
                    grabs: r.try_get::<Option<i64>, _>("grabs").ok().flatten().unwrap_or(0),
                    failed_grabs: r.try_get::<Option<i64>, _>("failed_grabs").ok().flatten().unwrap_or(0),
                    avg_ms: r.try_get::<Option<i64>, _>("avg_ms").ok().flatten().unwrap_or(0),
                    results: r.try_get::<Option<i64>, _>("results").ok().flatten().unwrap_or(0),
                    by_source: sources.iter().filter(|(i, _, _)| *i == id).map(|(_, s, n)| (if s.is_empty() { "matinee".into() } else { s.clone() }, *n)).collect(),
                }
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct HistoryQuery {
    #[serde(default)]
    indexer: Option<i64>,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    failed: bool,
    #[serde(default)]
    before: Option<i64>,
    #[serde(default)]
    limit: Option<i64>,
}

/// Every query, grab, test and sign-in, newest first.
async fn history(State(state): State<AppState>, _: Owner, q: Q<HistoryQuery>) -> AppResult<Json<Vec<QueryLog>>> {
    let mut filter = vec!["1 = 1".to_owned()];
    if let Some(i) = q.indexer {
        filter.push(format!("q.indexer_id = {i}"));
    }
    if matches!(q.kind.as_str(), "search" | "rss" | "test" | "grab" | "login") {
        filter.push(format!("q.kind = '{}'", q.kind));
    }
    if q.failed {
        filter.push("q.error IS NOT NULL".into());
    }
    if let Some(b) = q.before {
        filter.push(format!("q.id < {b}"));
    }
    let rows = sqlx::query(&format!(
        "SELECT q.*, i.name FROM indexer_queries q JOIN indexers i ON i.id = q.indexer_id WHERE {} ORDER BY q.id DESC LIMIT {}",
        filter.join(" AND "),
        q.limit.unwrap_or(100).clamp(1, 500)
    ))
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        rows.iter()
            .map(|r| QueryLog {
                id: r.get("id"),
                at: r.get("at"),
                indexer_id: r.get("indexer_id"),
                indexer: r.get("name"),
                kind: r.get("kind"),
                source: r.get("source"),
                query: r.get("query"),
                params: r.get("params"),
                results: r.get("results"),
                ms: r.get("ms"),
                error: r.get("error"),
                title: r.get("title"),
            })
            .collect(),
    ))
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
        seal_settings(state.indexers.get(&definition).as_deref(), &mut map);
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
    #[serde(default)]
    q: String,
    /// search, tv or movie
    #[serde(default)]
    kind: String,
    /// Comma-separated Newznab categories.
    #[serde(default)]
    cats: String,
    /// Comma-separated indexer ids (empty: all).
    #[serde(default)]
    indexers: String,
    #[serde(default)]
    season: Option<i64>,
    #[serde(default)]
    ep: Option<i64>,
    #[serde(default)]
    imdb: Option<String>,
    #[serde(default)]
    tvdb: Option<i64>,
    #[serde(default)]
    tmdb: Option<i64>,
}

/// Prowlarr-style ids typed into the box: {ImdbId:tt123} {TvdbId:71663} {Season:3} {Episode:2}.
fn id_tokens(q: &mut ManualSearch) {
    let re = regex::Regex::new(r"\{(\w+):([^}]*)\}").unwrap();
    let text = q.q.clone();
    for c in re.captures_iter(&text) {
        let v = c[2].trim().to_owned();
        match c[1].to_lowercase().as_str() {
            "imdbid" => q.imdb = Some(if v.starts_with("tt") { v } else { format!("tt{v}") }),
            "tvdbid" => q.tvdb = v.parse().ok(),
            "tmdbid" => q.tmdb = v.parse().ok(),
            "season" => q.season = v.parse().ok(),
            "episode" | "ep" => q.ep = v.parse().ok(),
            _ => {}
        }
    }
    q.q = re.replace_all(&text, "").split_whitespace().collect::<Vec<_>>().join(" ");
}

/// Marks the sources Premiumize has.
pub async fn mark_cached(state: &AppState, list: &mut [Source]) {
    let key = crate::debrid::key(state);
    let hashes: Vec<String> = list.iter().filter_map(|s| s.infohash.clone()).collect();
    if key.is_empty() || hashes.is_empty() {
        return;
    }
    let mut cached = HashMap::new();
    for chunk in hashes.chunks(100) {
        match state.debrid.api.cached(&key, chunk).await {
            Ok(c) => cached.extend(chunk.iter().cloned().zip(c)),
            Err(e) => tracing::warn!("Premiumize cache check failed: {e}"),
        }
    }
    for s in list {
        s.cached = s.infohash.as_ref().and_then(|h| cached.get(h)).copied().unwrap_or(false);
    }
}

pub fn to_source(r: Release) -> Source {
    let p = release::parse(&r.title);
    Source {
        score: release::score(&p, false, r.seeders, r.size, p.pack),
        resolution: p.resolution,
        source: p.source,
        codec: p.codec,
        hdr: p.hdr,
        audio: p.audio,
        languages: p.languages,
        pack: p.pack,
        group: p.group,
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
        cached: false,
        categories: r.categories,
        verdict: None,
    }
}

/// The Search page: every indexer (or the ones picked), by words, ids and category.
async fn manual_search(State(state): State<AppState>, _: Owner, q: Q<ManualSearch>) -> AppResult<Json<SourcesReply>> {
    let mut q = q.0;
    id_tokens(&mut q);
    let cats: Vec<u32> = q.cats.split(',').filter_map(|c| c.trim().parse().ok()).collect();
    let only: Vec<i64> = q.indexers.split(',').filter_map(|c| c.trim().parse().ok()).collect();
    let mode = match q.kind.as_str() {
        "tv" => "tv-search",
        "movie" => "movie-search",
        _ => "search",
    };
    if q.q.trim().is_empty() && q.imdb.is_none() && q.tvdb.is_none() && q.tmdb.is_none() {
        return Err(bad("Type what to look for."));
    }
    let query = Query {
        keywords: q.q.clone(),
        mode: mode.into(),
        season: q.season,
        episode: q.ep,
        imdb: q.imdb.clone(),
        tvdb: q.tvdb,
        tmdb: q.tmdb,
        categories: if cats.is_empty() {
            match mode {
                "tv-search" => vec![5000],
                "movie-search" => vec![2000],
                _ => Vec::new(),
            }
        } else {
            cats
        },
        ..Default::default()
    };
    let opts = SearchOpts { purpose: Purpose::Interactive, source: "manual", only: (!only.is_empty()).then_some(only.as_slice()) };
    let (found, errors, searched) = search_with(&state, &[query], opts).await;
    let mut sources: Vec<Source> = found.into_iter().map(to_source).collect();
    mark_cached(&state, &mut sources).await;
    sources.sort_by_key(|s| -s.seeders.unwrap_or(0));
    Ok(Json(SourcesReply { sources, errors, searched, done: true, ..Default::default() }))
}

#[derive(Deserialize)]
struct GrabRequest {
    source: SourceRef,
    /// auto, premiumize or qbittorrent
    #[serde(default)]
    route: String,
    #[serde(default)]
    category: String,
}

/// Fetches what a release links to (through the VPN, with the site's
/// cookies): a magnet link, or a .torrent file and its hash. Logged as a grab.
pub async fn fetch_release(state: &AppState, s: &SourceRef, source: &str) -> anyhow::Result<(Option<String>, Option<Vec<u8>>, Option<String>)> {
    let started = Instant::now();
    let row = sqlx::query("SELECT * FROM indexers WHERE id = ?").bind(s.indexer_id).fetch_optional(&state.db).await?;
    if let Some(row) = &row
        && let Some(why) = over_limit(state, row, true).await {
            anyhow::bail!("{} has {why}", row.get::<String, _>("name"));
        }
    let prefer_magnet = row.as_ref().map(|r| r.try_get::<bool, _>("prefer_magnet").unwrap_or(true)).unwrap_or(true);
    let r = async {
        let s = resolve_source(state, s).await?;
        // A magnet whenever there is one: a .torrent file is only downloaded
        // (through the VPN) when the site gives nothing else.
        let _ = prefer_magnet;
        if let Some(m) = s.magnet.clone() {
            return Ok((Some(m), None, s.infohash.clone()));
        }
        let link = s.download.clone().or(s.magnet.clone()).ok_or_else(|| anyhow::anyhow!("that release has no link"))?;
        let ix = match &row {
            Some(r) => load_indexer(state, r).await,
            None => None,
        };
        match engine::grab(&http_no_redirect(state)?, ix.as_ref(), &link).await? {
            engine::Grabbed::Magnet(m) => {
                let h = crate::premiumize::magnet_hash(&m);
                Ok((Some(m), None, h))
            }
            engine::Grabbed::Torrent(b) => {
                let h = crate::torrent_stream::info_hash(&b);
                Ok((None, Some(b), h))
            }
        }
    }
    .await;
    if row.is_some() {
        let err = r.as_ref().err().map(|e: &anyhow::Error| format!("{e:#}"));
        record(state, s.indexer_id, &[], 1, started.elapsed(), err.as_deref(), &Log { kind: "grab", source, title: Some(s.title.clone()) }).await;
    }
    r
}

/// Sends a release from the Search page to Premiumize or qBittorrent.
async fn grab(State(state): State<AppState>, Owner(owner): Owner, Json(g): Json<GrabRequest>) -> AppResult<Json<String>> {
    let (magnet, file, hash) = fetch_release(&state, &g.source, "manual").await.map_err(|e| bad(format!("{e:#}")))?;
    let key = crate::debrid::key(&state);
    let cached = match (&hash, g.route.as_str(), key.is_empty()) {
        (Some(h), "auto", false) => state.debrid.api.cached(&key, std::slice::from_ref(h)).await.ok().and_then(|v| v.first().copied()).unwrap_or(false),
        _ => false,
    };
    let to_debrid = g.route == "premiumize" || (g.route == "auto" && cached);
    if to_debrid {
        if key.is_empty() {
            return Err(bad("Set the Premiumize API key first (System › Settings)."));
        }
        let link = match (&magnet, &hash) {
            (Some(m), _) => m.clone(),
            (None, Some(h)) => format!("magnet:?xt=urn:btih:{h}&dn={}", url::form_urlencoded::byte_serialize(g.source.title.as_bytes()).collect::<String>()),
            _ => return Err(bad("Couldn't read that .torrent's hash for Premiumize.")),
        };
        let msg = crate::downloads::add_debrid(&state, owner.id, &link, hash.clone(), &g.category, false, false).await.map_err(|e| bad(format!("{e:#}")))?;
        return Ok(Json(msg));
    }
    match (&file, &magnet) {
        (Some(bytes), _) => {
            let mut fields = Vec::new();
            if !g.category.is_empty() {
                fields.push(("category", g.category.as_str()));
            }
            crate::torrent_stream::add_torrent_file(&state, bytes, &fields).await.map_err(|e| bad(format!("qBittorrent wouldn't take it: {e:#}")))?;
            Ok(Json("Added to qBittorrent".into()))
        }
        (None, Some(m)) => Ok(Json(crate::downloads::add_qbit(&state, m, &g.category).await.map_err(|e| bad(format!("{e:#}")))?)),
        _ => Err(bad("That release has no link.")),
    }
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
        .route("/api/search/grab", post(grab))
        .route("/api/indexers", get(list).post(create))
        .route("/api/indexers/definitions", get(catalog))
        .route("/api/indexers/import", post(import))
        .route("/api/indexers/sync", post(sync))
        .route("/api/indexers/test", post(test_all))
        .route("/api/indexers/stats", get(stats))
        .route("/api/indexers/history", get(history))
        .route("/api/indexers/feed-key", get(feed_key_api))
        .route("/api/indexers/{id}", put(update).delete(remove))
        .route("/api/indexers/{id}/test", post(test))
        .route("/api/indexers/{id}/retry", post(retry))
        .merge(feed::routes())
        .merge(arrs::routes())
}

#[cfg(test)]
mod vpn_tests {
    use super::{is_internal, quality_rank};

    #[test]
    fn preferred_quality_first_then_lower_then_higher() {
        let mut r = vec![2160, 480, 720, 1080, 0, 1440];
        r.sort_by_key(|x| quality_rank(*x, 1080));
        assert_eq!(r, vec![1080, 720, 1440, 2160, 480, 0]);
    }

    #[test]
    fn house_addresses_skip_the_vpn_and_sites_dont() {
        let i = |u: &str| is_internal(&url::Url::parse(u).unwrap());
        assert!(i("http://jackett:9117/api"));
        assert!(i("http://pia-vpn:9696/1/api"));
        assert!(i("http://192.168.1.10:9117/"));
        assert!(i("http://172.19.0.5/"));
        assert!(i("http://localhost:8080/"));
        assert!(!i("https://torrentio.strem.fun/stream/movie/tt1.json"));
        assert!(!i("https://1337x.to/search/x/1/"));
        assert!(!i("https://8.8.8.8/"));
    }
}
