//! Importing the library from the apps Matinee replaces: Sonarr and Sportarr
//! (series, episodes, files), Radarr (movies, files) and Jellyfin (cast,
//! collections, and everyone's watched state). Runs as a scheduled task until
//! Matinee owns acquisition (phase 7); re-running it is always safe.

use crate::AppState;
use anyhow::Context;
use chrono::Utc;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}
fn opt(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_owned)
}
fn int(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))).unwrap_or(0)
}

/// The API key from an *arr config.xml.
pub fn arr_key(path: &str) -> anyhow::Result<String> {
    let xml = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    let start = xml.find("<ApiKey>").context("no ApiKey in config.xml")? + 8;
    let end = xml[start..].find("</ApiKey>").context("no ApiKey in config.xml")?;
    Ok(xml[start..start + end].trim().to_owned())
}

/// Turn an app's path into Matinee's ("/data/Media/TV/x" → "/mnt/stuff/Media/TV/x").
pub fn map_path(state: &AppState, path: &str) -> String {
    for line in state.settings.list("library.path_map") {
        if let Some((from, to)) = line.split_once("=>") {
            let (from, to) = (from.trim().trim_end_matches('/'), to.trim().trim_end_matches('/'));
            if path == from || path.starts_with(&format!("{from}/")) {
                return format!("{to}{}", &path[from.len()..]);
            }
        }
    }
    path.to_owned()
}

pub struct Arr {
    http: reqwest::Client,
    base: String,
    key: String,
}

impl Arr {
    pub fn new(state: &AppState, name: &str) -> anyhow::Result<Option<Arr>> {
        let base = state.settings.text(&format!("library.{name}_url"));
        let config = state.settings.text(&format!("library.{name}_config"));
        if base.is_empty() || config.is_empty() {
            return Ok(None);
        }
        Ok(Some(Arr {
            http: reqwest::Client::builder().timeout(Duration::from_secs(60)).build()?,
            base: base.trim_end_matches('/').to_owned(),
            key: arr_key(&config)?,
        }))
    }

    pub async fn post(&self, path: &str, body: &Value) -> anyhow::Result<Value> {
        self.send(reqwest::Method::POST, path, body).await
    }

    pub async fn put(&self, path: &str, body: &Value) -> anyhow::Result<Value> {
        self.send(reqwest::Method::PUT, path, body).await
    }

    pub async fn delete(&self, path: &str) -> anyhow::Result<Value> {
        self.send(reqwest::Method::DELETE, path, &Value::Null).await
    }

    async fn send(&self, method: reqwest::Method, path: &str, body: &Value) -> anyhow::Result<Value> {
        let res = self
            .http
            .request(method, format!("{}/api/v3/{path}", self.base))
            .header("X-Api-Key", &self.key)
            .json(body)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("can't reach {} ({})", self.base, e.without_url()))?;
        let status = res.status();
        if !status.is_success() {
            let text = res.text().await.unwrap_or_default();
            anyhow::bail!("{} answered HTTP {} for {path}: {}", self.base, status.as_u16(), text.chars().take(300).collect::<String>());
        }
        Ok(res.json().await.unwrap_or(Value::Null))
    }

    /// An app's own API outside /api/v3 (Sportarr's native "api/leagues").
    pub async fn get_raw(&self, path: &str) -> anyhow::Result<Value> {
        let res = self.http.get(format!("{}/{}", self.base, path.trim_start_matches('/'))).header("X-Api-Key", &self.key).send().await.map_err(|e| anyhow::anyhow!("can't reach {} ({})", self.base, e.without_url()))?;
        if !res.status().is_success() {
            anyhow::bail!("{} answered HTTP {} for {path}", self.base, res.status().as_u16());
        }
        Ok(res.json().await?)
    }

    pub async fn get(&self, path: &str) -> anyhow::Result<Value> {
        let res = self
            .http
            .get(format!("{}/api/v3/{path}", self.base))
            .header("X-Api-Key", &self.key)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("can't reach {} ({})", self.base, e.without_url()))?;
        let status = res.status();
        if !status.is_success() {
            anyhow::bail!("{} answered HTTP {} for {path}", self.base, status.as_u16());
        }
        Ok(res.json().await?)
    }
}

fn image(v: &Value, kind: &str) -> Option<String> {
    v.get("images")?.as_array()?.iter().find(|i| s(i, "coverType") == kind).and_then(|i| opt(i, "remoteUrl").or_else(|| opt(i, "url")))
}

#[derive(Default, Debug)]
pub struct Report {
    pub titles: usize,
    pub episodes: usize,
    pub files: usize,
    pub removed: usize,
    pub people: usize,
    pub collections: usize,
    pub watch: usize,
    pub problems: Vec<String>,
}

impl Report {
    pub fn summary(&self) -> String {
        let mut text = format!(
            "{} titles, {} episodes, {} files, {} people, {} collections, {} watch records",
            self.titles, self.episodes, self.files, self.people, self.collections, self.watch
        );
        if self.removed > 0 {
            text.push_str(&format!("; removed {}", self.removed));
        }
        if !self.problems.is_empty() {
            text.push_str(&format!("; problems: {}", self.problems.join("; ")));
        }
        text
    }
}

/// The app's alternate titles (for matching release names).
async fn save_aliases(state: &AppState, id: i64, v: &Value) -> anyhow::Result<()> {
    let Some(list) = v.get("alternateTitles").and_then(Value::as_array) else { return Ok(()) };
    for a in list {
        let name = s(a, "title");
        let norm = crate::indexers::release::normalize(&name);
        if norm.is_empty() {
            continue;
        }
        let season = a.get("sceneSeasonNumber").or(a.get("seasonNumber")).and_then(Value::as_i64).filter(|n| *n >= 0);
        sqlx::query("INSERT OR IGNORE INTO title_aliases (title_id, name, norm, season) VALUES (?, ?, ?, ?)").bind(id).bind(&name).bind(&norm).bind(season).execute(&state.db).await?;
    }
    Ok(())
}

/// Insert or update a title; returns its id.
#[allow(clippy::too_many_arguments)]
async fn upsert_title(state: &AppState, source: &str, source_id: i64, kind: &str, v: &Value, extra: &HashMap<&str, Option<String>>) -> anyhow::Result<i64> {
    let now = Utc::now().to_rfc3339();
    let title = s(v, "title");
    let sort = opt(v, "sortTitle").unwrap_or_else(|| title.to_lowercase());
    let genres = v.get("genres").cloned().unwrap_or(json!([])).to_string();
    let rating = v
        .get("ratings")
        .and_then(|r| r.get("value").or_else(|| r.get("tmdb").and_then(|t| t.get("value"))).or_else(|| r.get("imdb").and_then(|t| t.get("value"))))
        .and_then(Value::as_f64);
    let get = |k: &str| extra.get(k).cloned().flatten();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO titles (kind, title, sort_title, original_title, year, overview, status, certification, runtime, genres, studio, rating,
            first_aired, last_aired, release_digital, release_physical, in_cinemas, path, monitored, poster, fanart, banner, logo, trailer,
            added_at, updated_at, source, source_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (source, source_id) DO UPDATE SET kind = excluded.kind, title = excluded.title, sort_title = excluded.sort_title,
            original_title = excluded.original_title, year = excluded.year, overview = excluded.overview, status = excluded.status,
            certification = excluded.certification, runtime = excluded.runtime, genres = excluded.genres, studio = excluded.studio,
            rating = excluded.rating, first_aired = excluded.first_aired, last_aired = excluded.last_aired,
            release_digital = excluded.release_digital, release_physical = excluded.release_physical, in_cinemas = excluded.in_cinemas,
            path = excluded.path, monitored = excluded.monitored, poster = excluded.poster, fanart = excluded.fanart,
            banner = excluded.banner, logo = excluded.logo, trailer = excluded.trailer, updated_at = excluded.updated_at
         RETURNING id",
    )
    .bind(kind)
    .bind(&title)
    .bind(sort)
    .bind(opt(v, "originalTitle"))
    .bind(v.get("year").and_then(Value::as_i64).filter(|y| *y > 0))
    .bind(s(v, "overview"))
    .bind(s(v, "status"))
    .bind(s(v, "certification"))
    .bind(int(v, "runtime"))
    .bind(genres)
    .bind(opt(v, "studio").or_else(|| opt(v, "network")).unwrap_or_default())
    .bind(rating)
    .bind(opt(v, "firstAired"))
    .bind(opt(v, "lastAired"))
    .bind(opt(v, "digitalRelease"))
    .bind(opt(v, "physicalRelease"))
    .bind(opt(v, "inCinemas"))
    .bind(get("path"))
    .bind(v.get("monitored").and_then(Value::as_bool).unwrap_or(false))
    .bind(image(v, "poster"))
    .bind(image(v, "fanart"))
    .bind(image(v, "banner"))
    .bind(image(v, "clearlogo"))
    .bind(opt(v, "youTubeTrailerId"))
    .bind(opt(v, "added").unwrap_or_else(|| now.clone()))
    .bind(&now)
    .bind(source)
    .bind(source_id)
    .fetch_one(&state.db)
    .await?;
    for (kind, key) in [("tmdb", "tmdbId"), ("tvdb", "tvdbId"), ("imdb", "imdbId"), ("tvmaze", "tvMazeId")] {
        let value = match v.get(key) {
            Some(Value::Number(n)) if n.as_i64().unwrap_or(0) > 0 => n.to_string(),
            Some(Value::String(x)) if !x.is_empty() => x.clone(),
            _ => continue,
        };
        sqlx::query("INSERT OR IGNORE INTO external_ids (title_id, kind, value) VALUES (?, ?, ?)").bind(id).bind(kind).bind(value).execute(&state.db).await?;
    }
    if source == "sportarr" {
        sqlx::query("INSERT OR IGNORE INTO external_ids (title_id, kind, value) VALUES (?, 'sportarr', ?)").bind(id).bind(source_id.to_string()).execute(&state.db).await?;
    }
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
async fn upsert_file(state: &AppState, title: i64, episode: Option<i64>, f: &Value, seen: &mut HashSet<String>) -> anyhow::Result<()> {
    let path = map_path(state, &s(f, "path"));
    if path.is_empty() {
        return Ok(());
    }
    let mi = f.get("mediaInfo").cloned().unwrap_or(Value::Null);
    let quality = f.get("quality").and_then(|q| q.get("quality")).map(|q| s(q, "name")).unwrap_or_default();
    let hdr = [s(&mi, "videoDynamicRangeType"), s(&mi, "videoDynamicRange")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    let present = tokio::fs::metadata(&path).await.is_ok();
    sqlx::query(
        "INSERT INTO media_files (title_id, episode_id, path, size, quality, resolution, video_codec, audio_codec, audio_channels, hdr,
            languages, subtitles, duration, release_group, added_at, present)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (path) DO UPDATE SET title_id = excluded.title_id, episode_id = excluded.episode_id, size = excluded.size,
            quality = excluded.quality, resolution = excluded.resolution, video_codec = excluded.video_codec,
            audio_codec = excluded.audio_codec, audio_channels = excluded.audio_channels, hdr = excluded.hdr,
            languages = excluded.languages, subtitles = excluded.subtitles, duration = excluded.duration,
            release_group = excluded.release_group, present = excluded.present",
    )
    .bind(title)
    .bind(episode)
    .bind(&path)
    .bind(int(f, "size"))
    .bind(quality)
    .bind(s(&mi, "resolution"))
    .bind(s(&mi, "videoCodec"))
    .bind(s(&mi, "audioCodec"))
    .bind(mi.get("audioChannels").and_then(Value::as_f64))
    .bind(hdr)
    .bind(s(&mi, "audioLanguages"))
    .bind(s(&mi, "subtitles"))
    .bind(s(&mi, "runTime"))
    .bind(s(f, "releaseGroup"))
    .bind(opt(f, "dateAdded").unwrap_or_else(|| Utc::now().to_rfc3339()))
    .bind(present)
    .execute(&state.db)
    .await?;
    seen.insert(path);
    Ok(())
}

/// Sonarr or Sportarr (same API).
async fn import_series_app(state: &AppState, app: &str, kind: &str, report: &mut Report) -> anyhow::Result<()> {
    let Some(arr) = Arr::new(state, app)? else { return Ok(()) };
    let series = arr.get("series").await?;
    let list = series.as_array().cloned().unwrap_or_default();
    let mut ids = Vec::new();
    for sr in &list {
        let sid = int(sr, "id");
        let path = opt(sr, "path").map(|p| map_path(state, &p));
        let id = upsert_title(state, app, sid, kind, sr, &HashMap::from([("path", path)])).await?;
        sqlx::query("UPDATE titles SET series_type = ? WHERE id = ?").bind(s(sr, "seriesType")).bind(id).execute(&state.db).await?;
        save_aliases(state, id, sr).await?;
        ids.push(id);
        report.titles += 1;
        let episodes = arr.get(&format!("episode?seriesId={sid}")).await?;
        let mut ep_ids: HashMap<i64, Vec<i64>> = HashMap::new();
        for e in episodes.as_array().into_iter().flatten() {
            let eid: i64 = sqlx::query_scalar(
                "INSERT INTO episodes (title_id, season, number, name, overview, air_date, air_date_utc, runtime, monitored, source_id, absolute)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT (title_id, source_id) DO UPDATE SET season = excluded.season, number = excluded.number, name = excluded.name,
                    overview = excluded.overview, air_date = excluded.air_date, air_date_utc = excluded.air_date_utc,
                    runtime = excluded.runtime, monitored = excluded.monitored, absolute = excluded.absolute
                 RETURNING id",
            )
            .bind(id)
            .bind(int(e, "seasonNumber"))
            .bind(int(e, "episodeNumber"))
            .bind(s(e, "title"))
            .bind(s(e, "overview"))
            .bind(opt(e, "airDate"))
            .bind(opt(e, "airDateUtc"))
            .bind(int(e, "runtime"))
            .bind(e.get("monitored").and_then(Value::as_bool).unwrap_or(false))
            .bind(int(e, "id"))
            .bind(e.get("absoluteEpisodeNumber").and_then(Value::as_i64).filter(|n| *n > 0))
            .fetch_one(&state.db)
            .await?;
            report.episodes += 1;
            if let Some(file) = e.get("episodeFileId").and_then(Value::as_i64).filter(|f| *f > 0) {
                ep_ids.entry(file).or_default().push(eid);
            }
        }
        // Episodes the app no longer has.
        let keep: Vec<i64> = episodes.as_array().into_iter().flatten().map(|e| int(e, "id")).collect();
        let existing: Vec<(i64, i64)> = sqlx::query_as("SELECT id, source_id FROM episodes WHERE title_id = ?").bind(id).fetch_all(&state.db).await?;
        for (eid, src) in existing {
            if !keep.contains(&src) {
                sqlx::query("DELETE FROM episodes WHERE id = ?").bind(eid).execute(&state.db).await?;
            }
        }
        let has_files = sr.get("statistics").and_then(|st| st.get("episodeFileCount")).and_then(Value::as_i64).unwrap_or(1) > 0;
        if has_files {
            let mut seen = HashSet::new();
            if let Ok(files) = arr.get(&format!("episodefile?seriesId={sid}")).await {
                sqlx::query("UPDATE episodes SET file_path = NULL WHERE title_id = ?").bind(id).execute(&state.db).await?;
                for f in files.as_array().into_iter().flatten() {
                    let eids = ep_ids.get(&int(f, "id")).cloned().unwrap_or_default();
                    upsert_file(state, id, eids.first().copied(), f, &mut seen).await?;
                    // Every episode the file holds (a double episode shares one file).
                    let path = map_path(state, &s(f, "path"));
                    for eid in eids {
                        sqlx::query("UPDATE episodes SET file_path = ? WHERE id = ?").bind(&path).bind(eid).execute(&state.db).await?;
                    }
                    report.files += 1;
                }
            }
        }
    }
    report.removed += remove_missing(state, app, &ids).await?;
    Ok(())
}

async fn import_radarr(state: &AppState, report: &mut Report) -> anyhow::Result<()> {
    let Some(arr) = Arr::new(state, "radarr")? else { return Ok(()) };
    let movies = arr.get("movie").await?;
    let mut ids = Vec::new();
    for m in movies.as_array().into_iter().flatten() {
        let path = opt(m, "path").map(|p| map_path(state, &p));
        let id = upsert_title(state, "radarr", int(m, "id"), "movie", m, &HashMap::from([("path", path)])).await?;
        save_aliases(state, id, m).await?;
        sqlx::query("UPDATE titles SET min_availability = ? WHERE id = ?").bind(opt(m, "minimumAvailability").unwrap_or_else(|| "released".into())).bind(id).execute(&state.db).await?;
        ids.push(id);
        report.titles += 1;
        if let Some(f) = m.get("movieFile") {
            let mut seen = HashSet::new();
            upsert_file(state, id, None, f, &mut seen).await?;
            report.files += 1;
        }
    }
    report.removed += remove_missing(state, "radarr", &ids).await?;
    Ok(())
}

/// Drop titles the app no longer has (their files stay on disk; only the catalog entry goes).
async fn remove_missing(state: &AppState, source: &str, keep: &[i64]) -> anyhow::Result<usize> {
    // An empty answer is more likely a hiccup than a wiped library: keep everything.
    if keep.is_empty() {
        return Ok(0);
    }
    let all: Vec<i64> = sqlx::query_scalar("SELECT id FROM titles WHERE source = ?").bind(source).fetch_all(&state.db).await?;
    let mut n = 0;
    for id in all {
        if !keep.contains(&id) {
            sqlx::query("DELETE FROM titles WHERE id = ?").bind(id).execute(&state.db).await?;
            n += 1;
        }
    }
    Ok(n)
}

/// Jellyfin: cast, collections and everyone's watch state.
pub struct Jellyfin {
    http: reqwest::Client,
    pub base: String,
    pub token: String,
}

impl Jellyfin {
    pub async fn sign_in(state: &AppState) -> anyhow::Result<Option<Jellyfin>> {
        static TOKEN: std::sync::Mutex<Option<(String, String, String)>> = std::sync::Mutex::new(None);
        let base = state.settings.text("library.jellyfin_url").trim_end_matches('/').to_owned();
        let user = state.settings.text("library.jellyfin_username");
        if base.is_empty() || user.is_empty() {
            return Ok(None);
        }
        let http = reqwest::Client::builder().timeout(Duration::from_secs(60)).build()?;
        // Reuse the token while it still works, so Jellyfin doesn't collect sessions.
        let cached = TOKEN.lock().unwrap().clone();
        if let Some((b, u, token)) = cached
            && b == base
            && u == user
        {
            let ok = http.get(format!("{base}/Users/Me")).header("X-Emby-Token", &token).send().await.is_ok_and(|r| r.status().is_success());
            if ok {
                return Ok(Some(Jellyfin { http, base, token }));
            }
        }
        let res = http
            .post(format!("{base}/Users/AuthenticateByName"))
            .header("X-Emby-Authorization", r#"MediaBrowser Client="Matinee", Device="Matinee server", DeviceId="matinee-server", Version="0.1""#)
            .json(&json!({ "Username": user, "Pw": state.settings.text("library.jellyfin_password") }))
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("can't reach Jellyfin ({})", e.without_url()))?;
        if !res.status().is_success() {
            anyhow::bail!("Jellyfin refused the sign-in (HTTP {})", res.status().as_u16());
        }
        let v: Value = res.json().await?;
        let token = s(&v, "AccessToken");
        *TOKEN.lock().unwrap() = Some((base.clone(), user, token.clone()));
        Ok(Some(Jellyfin { http, base, token }))
    }

    pub async fn get(&self, path: &str) -> anyhow::Result<Value> {
        let res = self.http.get(format!("{}/{path}", self.base)).header("X-Emby-Token", &self.token).send().await?;
        if !res.status().is_success() {
            anyhow::bail!("Jellyfin answered HTTP {} for {path}", res.status().as_u16());
        }
        Ok(res.json().await?)
    }
}

/// Matinee title ids by external id ("tmdb:123", "tvdb:456", "imdb:tt...").
async fn id_index(state: &AppState) -> anyhow::Result<HashMap<String, i64>> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as("SELECT kind, value, title_id FROM external_ids").fetch_all(&state.db).await?;
    Ok(rows.into_iter().map(|(k, v, t)| (format!("{k}:{v}"), t)).collect())
}

fn match_item(index: &HashMap<String, i64>, item: &Value) -> Option<i64> {
    let ids = item.get("ProviderIds")?;
    for (key, kind) in [("Tmdb", "tmdb"), ("Tvdb", "tvdb"), ("Imdb", "imdb")] {
        if let Some(v) = ids.get(key).and_then(Value::as_str).filter(|v| !v.is_empty())
            && let Some(id) = index.get(&format!("{kind}:{v}"))
        {
            return Some(*id);
        }
    }
    None
}

async fn import_jellyfin(state: &AppState, report: &mut Report) -> anyhow::Result<()> {
    let Some(jf) = Jellyfin::sign_in(state).await? else { return Ok(()) };
    let index = id_index(state).await?;
    // Cast and crew.
    let items = jf.get("Items?Recursive=true&IncludeItemTypes=Movie,Series&Fields=ProviderIds,People").await?;
    let mut jf_series: HashMap<String, i64> = HashMap::new();
    for item in items.get("Items").and_then(Value::as_array).into_iter().flatten() {
        let Some(title) = match_item(&index, item) else { continue };
        if s(item, "Type") == "Series" {
            jf_series.insert(s(item, "Id"), title);
        }
        sqlx::query("DELETE FROM credits WHERE title_id = ?").bind(title).execute(&state.db).await?;
        for (ord, p) in item.get("People").and_then(Value::as_array).into_iter().flatten().take(40).enumerate() {
            let key = format!("jellyfin:{}", s(p, "Id"));
            let image = p.get("PrimaryImageTag").and_then(Value::as_str).map(|_| format!("jf:Items/{}/Images/Primary", s(p, "Id")));
            let pid: i64 = sqlx::query_scalar(
                "INSERT INTO people (name, image, source_key) VALUES (?, ?, ?)
                 ON CONFLICT (source_key) DO UPDATE SET name = excluded.name, image = excluded.image RETURNING id",
            )
            .bind(s(p, "Name"))
            .bind(image)
            .bind(key)
            .fetch_one(&state.db)
            .await?;
            let role = match s(p, "Type").as_str() {
                "Actor" | "GuestStar" => "actor",
                "Director" => "director",
                "Writer" => "writer",
                "Producer" => "producer",
                _ => "crew",
            };
            sqlx::query("INSERT OR IGNORE INTO credits (title_id, person_id, role, character, ord) VALUES (?, ?, ?, ?, ?)")
                .bind(title)
                .bind(pid)
                .bind(role)
                .bind(s(p, "Role"))
                .bind(ord as i64)
                .execute(&state.db)
                .await?;
            report.people += 1;
        }
    }
    // Collections.
    let sets = jf.get("Items?Recursive=true&IncludeItemTypes=BoxSet&Fields=Overview").await?;
    for set in sets.get("Items").and_then(Value::as_array).into_iter().flatten() {
        let cid: i64 = sqlx::query_scalar(
            "INSERT INTO collections (name, overview, poster, source_key) VALUES (?, ?, ?, ?)
             ON CONFLICT (source_key) DO UPDATE SET name = excluded.name, overview = excluded.overview, poster = excluded.poster RETURNING id",
        )
        .bind(s(set, "Name"))
        .bind(s(set, "Overview"))
        .bind(format!("jf:Items/{}/Images/Primary", s(set, "Id")))
        .bind(format!("jellyfin:{}", s(set, "Id")))
        .fetch_one(&state.db)
        .await?;
        sqlx::query("DELETE FROM collection_titles WHERE collection_id = ?").bind(cid).execute(&state.db).await?;
        let children = jf.get(&format!("Items?ParentId={}&Fields=ProviderIds", s(set, "Id"))).await?;
        for c in children.get("Items").and_then(Value::as_array).into_iter().flatten() {
            if let Some(t) = match_item(&index, c) {
                sqlx::query("INSERT OR IGNORE INTO collection_titles (collection_id, title_id) VALUES (?, ?)").bind(cid).bind(t).execute(&state.db).await?;
            }
        }
        report.collections += 1;
    }
    // Watch state, for every Matinee account with the same user name.
    let users: Vec<(i64, String, String)> = sqlx::query_as("SELECT id, username, display_name FROM users").fetch_all(&state.db).await?;
    let jf_users = jf.get("Users").await?;
    for ju in jf_users.as_array().into_iter().flatten() {
        let name = s(ju, "Name").to_lowercase();
        let Some((uid, _, _)) = users.iter().find(|(_, u, d)| *u == name || d.to_lowercase() == name) else { continue };
        let jid = s(ju, "Id");
        let watched = jf
            .get(&format!("Users/{jid}/Items?Recursive=true&IncludeItemTypes=Movie,Episode&Fields=ProviderIds&EnableUserData=true&Filters=IsPlayed"))
            .await?;
        let resumable = jf.get(&format!("Users/{jid}/Items?Recursive=true&IncludeItemTypes=Movie,Episode&Fields=ProviderIds&EnableUserData=true&Filters=IsResumable")).await?;
        let favorites = jf.get(&format!("Users/{jid}/Items?Recursive=true&IncludeItemTypes=Movie,Series&Fields=ProviderIds&EnableUserData=true&Filters=IsFavorite")).await?;
        for item in [watched, resumable, favorites].iter().flat_map(|v| v.get("Items").and_then(Value::as_array).cloned().unwrap_or_default()) {
            let ud = item.get("UserData").cloned().unwrap_or(Value::Null);
            let played = ud.get("Played").and_then(Value::as_bool).unwrap_or(false);
            let position = ud.get("PlaybackPositionTicks").and_then(Value::as_i64).unwrap_or(0) / 10_000_000;
            let count = int(&ud, "PlayCount");
            let last = opt(&ud, "LastPlayedDate");
            let fav = ud.get("IsFavorite").and_then(Value::as_bool).unwrap_or(false);
            let (title_id, episode_id) = if s(&item, "Type") == "Episode" {
                let Some(series) = jf_series.get(&s(&item, "SeriesId")) else { continue };
                let ep: Option<i64> = sqlx::query_scalar("SELECT id FROM episodes WHERE title_id = ? AND season = ? AND number = ?")
                    .bind(series)
                    .bind(int(&item, "ParentIndexNumber"))
                    .bind(int(&item, "IndexNumber"))
                    .fetch_optional(&state.db)
                    .await?;
                let Some(ep) = ep else { continue };
                (None, Some(ep))
            } else {
                let Some(t) = match_item(&index, &item) else { continue };
                (Some(t), None)
            };
            let conflict = if title_id.is_some() { "(user_id, title_id) WHERE title_id IS NOT NULL" } else { "(user_id, episode_id) WHERE episode_id IS NOT NULL" };
            sqlx::query(&format!(
                "INSERT INTO watch_state (user_id, title_id, episode_id, played, position, play_count, last_played, favorite) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT {conflict} DO UPDATE SET played = excluded.played, position = excluded.position, play_count = excluded.play_count,
                    last_played = excluded.last_played, favorite = excluded.favorite"
            ))
            .bind(uid)
            .bind(title_id)
            .bind(episode_id)
            .bind(played)
            .bind(position)
            .bind(count)
            .bind(last)
            .bind(fav)
            .execute(&state.db)
            .await?;
            report.watch += 1;
        }
    }
    Ok(())
}

/// The newest Stremio library entries (it keeps `library` plus `library_recent`).
async fn read_stremio(storage: &str) -> anyhow::Result<Vec<Value>> {
    fn find(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>, depth: usize) {
        if depth > 6 {
            return;
        }
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                // The web inspector keeps its own, unrelated store.
                if !p.to_string_lossy().contains("WebInspector") {
                    find(&p, out, depth + 1);
                }
            } else if p.ends_with("LocalStorage/localstorage.sqlite3") {
                out.push(p);
            }
        }
    }
    let mut dbs = Vec::new();
    find(std::path::Path::new(storage), &mut dbs, 0);
    let mut merged: HashMap<(String, String), Value> = HashMap::new();
    for db in dbs {
        let conn = read_stores(&db).await?;
        for raw in conn {
            let v: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
            let items = v.get("items").cloned().unwrap_or(Value::Null);
            let list: Vec<Value> = match items {
                Value::Object(m) => m.into_values().collect(),
                Value::Array(a) => a,
                _ => vec![],
            };
            for item in list {
                let key = (s(&item, "type"), s(&item, "_id").to_lowercase());
                let newer = merged.get(&key).is_none_or(|old| s(&item, "_mtime") >= s(old, "_mtime"));
                if newer {
                    merged.insert(key, item);
                }
            }
        }
    }
    Ok(merged
        .into_values()
        .filter(|v| matches!(s(v, "type").as_str(), "movie" | "series"))
        .filter(|v| !v.get("removed").and_then(Value::as_bool).unwrap_or(false) && !v.get("temp").and_then(Value::as_bool).unwrap_or(false))
        .collect())
}

/// The two library stores from Stremio's local storage (values are UTF-16 text).
async fn read_stores(db: &std::path::Path) -> anyhow::Result<Vec<String>> {
    use sqlx::ConnectOptions;
    {
        {
            let mut conn = sqlx::sqlite::SqliteConnectOptions::new().filename(db).read_only(true).immutable(true).connect().await?;
            let rows: Vec<(Vec<u8>,)> = sqlx::query_as("SELECT CAST(value AS BLOB) FROM ItemTable WHERE key IN ('library', 'library_recent')").fetch_all(&mut conn).await?;
            Ok(rows
                .into_iter()
                .map(|(b,)| {
                    // WebKit stores UTF-16LE; fall back to UTF-8.
                    if b.len() % 2 == 0 && b.get(1) == Some(&0) {
                        let units: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                        String::from_utf16_lossy(&units)
                    } else {
                        String::from_utf8_lossy(&b).into_owned()
                    }
                })
                .collect())
        }
    }
}

async fn import_stremio(state: &AppState, report: &mut Report) -> anyhow::Result<()> {
    let storage = state.settings.text("library.stremio_storage");
    if storage.is_empty() || !std::path::Path::new(&storage).is_dir() {
        return Ok(());
    }
    let items = read_stremio(&storage).await?;
    // Whose Stremio it is: the named account, else the first owner.
    let wanted = state.settings.text("library.stremio_user");
    let uid: Option<i64> = if wanted.is_empty() {
        sqlx::query_scalar("SELECT id FROM users WHERE role = 'owner' ORDER BY id LIMIT 1").fetch_optional(&state.db).await?
    } else {
        sqlx::query_scalar("SELECT id FROM users WHERE username = ?").bind(wanted.to_lowercase()).fetch_optional(&state.db).await?
    };
    let index = id_index(state).await?;
    let mut keep = Vec::new();
    for item in &items {
        let imdb = s(item, "_id");
        let Some(digits) = imdb.strip_prefix("tt").filter(|d| d.chars().all(|c| c.is_ascii_digit()) && !d.is_empty()) else { continue };
        let kind = if s(item, "type") == "movie" { "movie" } else { "series" };
        let title_id = match index.get(&format!("imdb:{imdb}")) {
            Some(id) => *id,
            None if s(item, "name").trim().is_empty() => continue,
            None => {
                // Not in the library yet: keep it as a title with nothing on the drive.
                let source_id: i64 = digits.parse::<i64>()? * 10 + if kind == "movie" { 1 } else { 2 };
                let v = json!({ "title": s(item, "name"), "imdbId": imdb, "images": [{"coverType": "poster", "remoteUrl": s(item, "poster")}] });
                let id = upsert_title(state, "stremio", source_id, kind, &v, &HashMap::new()).await?;
                keep.push(id);
                report.titles += 1;
                id
            }
        };
        let Some(uid) = uid else { continue };
        let st = item.get("state").cloned().unwrap_or(Value::Null);
        let last = opt(&st, "lastWatched");
        let offset = int(&st, "timeOffset") / 1000;
        let played = int(&st, "flaggedWatched") > 0 || (int(&st, "timesWatched") > 0 && offset == 0);
        // The Stremio library is the person's watchlist: favorites here.
        sqlx::query(
            "INSERT INTO watch_state (user_id, title_id, favorite) VALUES (?, ?, 1)
             ON CONFLICT (user_id, title_id) WHERE title_id IS NOT NULL DO UPDATE SET favorite = 1",
        )
        .bind(uid)
        .bind(title_id)
        .execute(&state.db)
        .await?;
        let target: Option<(Option<i64>, Option<i64>)> = if kind == "movie" {
            Some((Some(title_id), None))
        } else {
            // video_id is "tt123:season:episode".
            let video = s(&st, "video_id");
            let parts: Vec<&str> = video.split(':').collect();
            match (parts.get(1).and_then(|x| x.parse::<i64>().ok()), parts.get(2).and_then(|x| x.parse::<i64>().ok())) {
                (Some(season), Some(number)) => sqlx::query_scalar::<_, i64>("SELECT id FROM episodes WHERE title_id = ? AND season = ? AND number = ?")
                    .bind(title_id)
                    .bind(season)
                    .bind(number)
                    .fetch_optional(&state.db)
                    .await?
                    .map(|e| (None, Some(e))),
                _ => None,
            }
        };
        if let (Some((t, e)), Some(last)) = (target, last.clone()) {
            if offset == 0 && !played {
                continue;
            }
            let conflict = if t.is_some() { "(user_id, title_id) WHERE title_id IS NOT NULL" } else { "(user_id, episode_id) WHERE episode_id IS NOT NULL" };
            // Only newer than what's there (Jellyfin may know a later viewing).
            sqlx::query(&format!(
                "INSERT INTO watch_state (user_id, title_id, episode_id, played, position, play_count, last_played) VALUES (?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT {conflict} DO UPDATE SET played = excluded.played, position = excluded.position,
                    play_count = MAX(watch_state.play_count, excluded.play_count), last_played = excluded.last_played
                 WHERE watch_state.last_played IS NULL OR watch_state.last_played < excluded.last_played"
            ))
            .bind(uid)
            .bind(t)
            .bind(e)
            .bind(played)
            .bind(if played { 0 } else { offset })
            .bind(int(&st, "timesWatched"))
            .bind(last)
            .execute(&state.db)
            .await?;
            report.watch += 1;
        }
    }
    report.removed += remove_missing(state, "stremio", &keep).await?;
    Ok(())
}

/// The scheduled task.
pub async fn run(state: &AppState) -> anyhow::Result<String> {
    let mut report = Report::default();
    for (app, kind) in [("sonarr", "series"), ("sportarr", "sports")] {
        if let Err(e) = import_series_app(state, app, kind, &mut report).await {
            report.problems.push(format!("{app}: {e:#}"));
        }
    }
    // Sportarr's own data: event ids, card parts, which part each file is.
    if let Err(e) = crate::acquire::sports::enrich_from_sportarr(state).await {
        report.problems.push(format!("sportarr events: {e:#}"));
    }
    if let Err(e) = import_radarr(state, &mut report).await {
        report.problems.push(format!("radarr: {e:#}"));
    }
    if let Err(e) = import_jellyfin(state, &mut report).await {
        report.problems.push(format!("jellyfin: {e:#}"));
    }
    // Retired Jellyfin: its database still has the watching from before.
    match crate::library::jellyfin_db::import(state).await {
        Ok(n) => report.watch += n,
        Err(e) => report.problems.push(format!("jellyfin database: {e:#}")),
    }
    if let Err(e) = import_stremio(state, &mut report).await {
        report.problems.push(format!("stremio: {e:#}"));
    }
    let summary = report.summary();
    if report.titles == 0 && !report.problems.is_empty() {
        anyhow::bail!("{summary}");
    }
    Ok(summary)
}
