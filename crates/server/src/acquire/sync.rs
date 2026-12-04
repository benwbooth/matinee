//! Monitoring and grabbing: an RSS check of every indexer every few minutes
//! and a slow, steady search for wanted episodes and movies. Each release is
//! matched to the library, judged by the decision engine against what's on
//! disk, and the best one per episode/movie is kept.
//!
//! In **shadow** mode (the default until cutover) nothing is downloaded: the
//! pick is written down, and a comparison task reads what Sonarr, Radarr and
//! Sportarr actually grabbed so both choices can be compared. In **matinee**
//! mode the pick is sent to Premiumize (when it has it) or qBittorrent.

use super::catalog::{self, Catalog, Want};
use super::engine::{self, Candidate};
use crate::indexers::engine::{Query, Release};
use crate::indexers::{self, search_words, Purpose, SearchOpts};
use crate::library::import::Arr;
use crate::AppState;
use chrono::{TimeDelta, Utc};
use matinee_core::*;
use serde_json::Value;
use sqlx::Row;
use std::collections::HashMap;
use std::sync::Mutex;

pub static LAST_RSS: Mutex<Option<String>> = Mutex::new(None);

/// off, shadow or matinee, for a kind of title.
pub fn mode(state: &AppState, kind: &str) -> String {
    let key = match kind {
        "movie" => "acquire.movie_mode",
        "sports" => "acquire.sports_mode",
        _ => "acquire.series_mode",
    };
    state.settings.text(key)
}

fn any_on(state: &AppState) -> bool {
    ["series", "movie", "sports"].iter().any(|k| mode(state, k) != "off")
}

/// One pick, ready to record or grab.
struct Pick {
    title_id: i64,
    episode_ids: Vec<i64>,
    reason: &'static str,
    release: Release,
    decision: ReleaseDecision,
    cached: bool,
    candidates: i64,
}

/// Judges releases against what's wanted; returns the best per episode set.
async fn consider(state: &AppState, cat: &Catalog, releases: Vec<Release>) -> Vec<Pick> {
    // Which releases are for something wanted, and what's on disk for it.
    struct Hit {
        release: Release,
        title_id: i64,
        episode_ids: Vec<i64>,
        /// Every file it would replace: it must be an upgrade for each one.
        existing: Vec<ReleaseDecision>,
        reason: &'static str,
    }
    let mut hits = Vec::new();
    for r in releases {
        let Some((tid, eps)) = cat.match_release(&r.title) else { continue };
        if super::queue::blocklisted(state, tid, &r).await {
            continue;
        }
        let Some(t) = cat.titles.get(&tid) else { continue };
        if mode(state, &t.kind) == "off" {
            continue;
        }
        let wants: Vec<Option<Want>> = if eps.is_empty() {
            vec![cat.movie_want(t)]
        } else if t.kind == "sports" {
            // The card part this release is, and whether that part is wanted.
            let part = super::sports::part_of_release(&r.title);
            eps.iter().filter_map(|e| cat.episodes.get(e)).map(|e| cat.sports_want(e, part, true)).collect()
        } else {
            eps.iter().filter_map(|e| cat.episodes.get(e)).map(|e| cat.episode_want(e)).collect()
        };
        if !wants.iter().any(Option::is_some) {
            continue;
        }
        // Several episodes (a pack or multi-episode release): as Sonarr, none of
        // them may be unmonitored, every aired one must be wanted, and it must
        // be an upgrade for every file it would replace.
        let mut existing: Vec<ReleaseDecision> = Vec::new();
        if eps.len() > 1 {
            let covered: Vec<&catalog::Episode> = eps.iter().filter_map(|e| cat.episodes.get(e)).filter(|e| e.aired && e.season > 0).collect();
            if covered.iter().any(|e| !e.monitored) {
                continue;
            }
            let aired: Vec<&Option<Want>> = eps.iter().zip(&wants).filter(|(e, _)| cat.episodes.get(e).is_some_and(|x| x.aired && x.monitored)).map(|(_, w)| w).collect();
            if aired.iter().any(|w| w.is_none()) {
                continue;
            }
            existing = covered.iter().filter_map(|e| cat.episode_file_decision(e)).collect();
        } else {
            existing.extend(wants.iter().flatten().filter_map(|w| match w {
                Want::Upgrade(d) => Some(d.clone()),
                Want::Missing => None,
            }));
        }
        let missing = wants.iter().flatten().any(|w| *w == Want::Missing);
        hits.push(Hit { release: r, title_id: tid, episode_ids: eps, existing, reason: if missing { "missing" } else { "upgrade" } });
    }
    if hits.is_empty() {
        return Vec::new();
    }
    // Which ones Premiumize has (it changes the score).
    let mut sources: Vec<Source> = hits.iter().map(|h| indexers::to_source(h.release.clone())).collect();
    indexers::mark_cached(state, &mut sources).await;
    let mut best: HashMap<(i64, Vec<i64>), (Pick, Candidate)> = HashMap::new();
    let mut counts: HashMap<(i64, Vec<i64>), i64> = HashMap::new();
    for (h, s) in hits.into_iter().zip(sources) {
        let t = &cat.titles[&h.title_id];
        let Some(profile) = cat.profile(t) else { continue };
        let runtime = h.episode_ids.first().and_then(|e| cat.episodes.get(e)).and_then(|e| e.runtime).or(t.runtime);
        let c = Candidate {
            title: h.release.title.clone(),
            size: h.release.size,
            kind: if t.kind == "movie" { "movie".into() } else { "series".into() },
            runtime,
            episodes: (!h.episode_ids.is_empty()).then(|| h.episode_ids.len() as i64),
            cached: s.cached,
            seeders: h.release.seeders,
            min_seeders: Some(1),
            ..Default::default()
        };
        // Judged against each file it would replace (a pack must beat them all).
        let mut d = engine::decide(&cat.rules, profile, &c, None);
        for ex in &h.existing {
            let one = engine::decide(&cat.rules, profile, &c, Some(ex));
            for r in one.rejections {
                if !d.rejections.contains(&r) {
                    d.rejections.push(r);
                }
            }
        }
        d.accepted = d.rejections.is_empty();
        let key = (h.title_id, h.episode_ids.clone());
        *counts.entry(key.clone()).or_default() += 1;
        if !d.accepted {
            continue;
        }
        let better = match best.get(&key) {
            Some((old, oc)) => engine::better((&d, &c), (&old.decision, oc)) == std::cmp::Ordering::Greater,
            None => true,
        };
        if better {
            best.insert(key, (Pick { title_id: h.title_id, episode_ids: h.episode_ids, reason: h.reason, release: h.release, decision: d, cached: s.cached, candidates: 0 }, c));
        }
    }
    // Best first; a pick whose episodes another better pick already covers is
    // dropped (Sonarr's "already grabbed in this batch").
    let mut all: Vec<(Pick, Candidate)> = best
        .into_iter()
        .map(|(k, (mut p, c))| {
            p.candidates = counts.get(&k).copied().unwrap_or(0);
            (p, c)
        })
        .collect();
    all.sort_by(|a, b| engine::better((&b.0.decision, &b.1), (&a.0.decision, &a.1)));
    let mut taken: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (p, _) in all {
        let keys: Vec<(i64, i64)> = if p.episode_ids.is_empty() { vec![(p.title_id, 0)] } else { p.episode_ids.iter().map(|e| (p.title_id, *e)).collect() };
        if keys.iter().any(|k| taken.contains(k)) {
            continue;
        }
        taken.extend(keys);
        out.push(p);
    }
    out
}

/// Writes a pick down (shadow) or grabs it (matinee), unless an as-good pick
/// for the same thing was recorded in the last three days.
async fn act(state: &AppState, cat: &Catalog, picks: Vec<Pick>, via: &str) -> (usize, usize) {
    let (mut recorded, mut grabbed) = (0, 0);
    let since = (Utc::now() - TimeDelta::days(3)).to_rfc3339();
    for p in picks {
        let eps = serde_json::to_string(&p.episode_ids).unwrap_or_else(|_| "[]".into());
        // Grabs still on their way only: once one is imported, the file on
        // the drive is what an upgrade is judged against (a grab scored before
        // a rule changed blocked its own upgrade: Dexter S2E6, 2026-12-04).
        let best_before: Option<i64> = sqlx::query_scalar(
            "SELECT MAX(d.score) FROM acquire_decisions d WHERE d.title_id = ? AND d.episode_ids = ? AND d.at > ?
             AND NOT EXISTS (SELECT 1 FROM acquire_downloads a WHERE a.decision_id = d.id AND a.state IN ('imported', 'failed'))",
        )
            .bind(p.title_id)
            .bind(&eps)
            .bind(&since)
            .fetch_one(&state.db)
            .await
            .ok()
            .flatten();
        if best_before.is_some_and(|b| b >= p.decision.score) {
            continue;
        }
        let kind = cat.titles.get(&p.title_id).map(|t| t.kind.clone()).unwrap_or_default();
        let link = SourceRef { title: p.release.title.clone(), magnet: p.release.magnet.clone(), download: p.release.download.clone().or(p.release.details.clone()), infohash: p.release.infohash.clone(), indexer_id: p.release.indexer_id };
        let live = mode(state, &kind) == "matinee";
        // Already downloading something for these episodes: let that finish.
        if live && super::queue::busy(state, p.title_id, &p.episode_ids).await {
            continue;
        }
        // Never start a download that would take the drive below the clean-up's
        // free-space floor (it's tried again on the next check).
        if live && !crate::retention::fits(state, p.release.size as i64) {
            tracing::info!("not downloading {}: it would go below the free-space floor", p.release.title);
            continue;
        }
        let mut grab_info = None;
        let (action, message) = if live {
            match grab(state, &link, p.cached, &kind).await {
                Ok(g) => {
                    grabbed += 1;
                    let m = g.message.clone();
                    grab_info = Some(g);
                    ("grabbed", Some(m))
                }
                Err(e) => ("failed", Some(format!("{e:#}"))),
            }
        } else {
            ("shadow", None)
        };
        let r = sqlx::query_scalar::<_, i64>(
            "INSERT OR IGNORE INTO acquire_decisions (at, title_id, episode_ids, via, action, reason, release_title, indexer_id, indexer, quality, score, cached, size, seeders, link, candidates, message)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(Utc::now().to_rfc3339())
        .bind(p.title_id)
        .bind(&eps)
        .bind(via)
        .bind(action)
        .bind(p.reason)
        .bind(&p.release.title)
        .bind(p.release.indexer_id)
        .bind(&p.release.indexer)
        .bind(&p.decision.quality)
        .bind(p.decision.score)
        .bind(p.cached)
        .bind(p.release.size as i64)
        .bind(p.release.seeders)
        .bind(serde_json::to_string(&link).unwrap_or_default())
        .bind(p.candidates)
        .bind(message)
        .fetch_optional(&state.db)
        .await;
        if let Ok(Some(decision_id)) = r {
            recorded += 1;
            if let Some(g) = grab_info {
                super::queue::track(state, decision_id, p.title_id, &p.episode_ids, &p.release.title, p.release.indexer_id, &p.decision.quality, &g).await;
            }
        }
    }
    (recorded, grabbed)
}

/// Where a grab went.
pub struct Grab {
    pub message: String,
    /// premiumize or qbittorrent
    pub route: &'static str,
    pub hash: Option<String>,
}

/// Sends a release to Premiumize (it has it, or acquire.uncached_route says
/// so) or qBittorrent (also when Premiumize refuses it).
pub async fn grab(state: &AppState, src: &SourceRef, cached: bool, kind: &str) -> anyhow::Result<Grab> {
    let (magnet, file, hash) = indexers::fetch_release(state, src, "matinee").await?;
    let category = match kind {
        "movie" => "matinee-movies",
        "sports" => "matinee-sports",
        _ => "matinee-tv",
    };
    let premiumize = cached || state.settings.text("acquire.uncached_route") != "qbittorrent";
    if premiumize && !crate::debrid::key(state).is_empty()
        && let Some(link) = magnet.clone().or_else(|| hash.as_ref().map(|h| format!("magnet:?xt=urn:btih:{h}"))) {
            let owner: i64 = sqlx::query_scalar("SELECT id FROM users WHERE role = 'owner' ORDER BY id LIMIT 1").fetch_optional(&state.db).await?.unwrap_or(0);
            match crate::downloads::add_debrid(state, owner, &link, hash.clone(), category, false, false).await {
                Ok(message) => return Ok(Grab { message, route: "premiumize", hash }),
                Err(e) if cached => return Err(e),
                Err(e) => tracing::warn!("Premiumize refused {link}: {e:#}; sending it to qBittorrent"),
            }
        }
    let message = match (file, magnet) {
        (Some(bytes), _) => {
            crate::torrent_stream::add_torrent_file(state, &bytes, &[("category", category)]).await?;
            "Added to qBittorrent".to_owned()
        }
        (None, Some(m)) => crate::downloads::add_qbit(state, &m, category).await?,
        _ => anyhow::bail!("that release has no link"),
    };
    Ok(Grab { message, route: "qbittorrent", hash })
}

/// The RSS check: every indexer's newest releases, judged against what's wanted.
pub async fn rss(state: &AppState) -> anyhow::Result<String> {
    if !any_on(state) {
        return Ok("Off".into());
    }
    let cat = catalog::load(state).await?;
    let mut queries = Vec::new();
    if mode(state, "series") != "off" || mode(state, "sports") != "off" {
        queries.push(Query { mode: "tv-search".into(), categories: vec![5000], ..Default::default() });
    }
    if mode(state, "movie") != "off" {
        queries.push(Query { mode: "movie-search".into(), categories: vec![2000], ..Default::default() });
    }
    let (found, errors, searched) = indexers::search_with(state, &queries, SearchOpts { purpose: Purpose::Rss, source: "matinee", only: None }).await;
    let n = found.len();
    let picks = consider(state, &cat, found).await;
    let (recorded, grabbed) = act(state, &cat, picks, "rss").await;
    *LAST_RSS.lock().unwrap() = Some(Utc::now().to_rfc3339());
    Ok(format!(
        "{n} new releases from {} indexers{}; {recorded} picks{}",
        searched.len(),
        if errors.is_empty() { String::new() } else { format!(" ({} failed)", errors.len()) },
        if grabbed > 0 { format!(", {grabbed} downloading") } else { String::new() }
    ))
}

fn queries_for(cat: &Catalog, t: &catalog::Title, eps: &[&catalog::Episode], season_pack: bool) -> Vec<Query> {
    let words = search_words(&t.title);
    if t.kind == "movie" {
        return vec![Query { keywords: t.year.map(|y| format!("{words} {y}")).unwrap_or(words), mode: "movie-search".into(), imdb: t.imdb.clone(), tmdb: t.tmdb, year: t.year, categories: vec![2000], ..Default::default() }];
    }
    if t.kind == "sports" {
        let mut out = Vec::new();
        for e in eps.iter().take(3) {
            for term in super::sports::search_terms(&e.name) {
                out.push(Query { keywords: term, mode: "search".into(), categories: vec![5060, 5000], ..Default::default() });
            }
        }
        return out;
    }
    let anime = t.series_type == "anime";
    let base = Query { keywords: words.clone(), mode: "tv-search".into(), imdb: t.imdb.clone(), tvdb: t.tvdb, categories: if anime { vec![5000, 5070] } else { vec![5000] }, ..Default::default() };
    let mut out = Vec::new();
    if season_pack
        && let Some(e) = eps.first() {
            out.push(Query { season: Some(e.season), ..base.clone() });
        }
    for e in eps.iter().take(3) {
        if anime && let Some(a) = e.absolute {
            out.push(Query { keywords: format!("{words} {a:02}"), mode: "search".into(), categories: vec![5070, 5000], ..Default::default() });
        }
        if t.series_type == "daily"
            && let Some(d) = &e.air_date {
                out.push(Query { keywords: format!("{words} {}", d.replace('-', " ")), mode: "search".into(), categories: vec![5000], ..Default::default() });
                continue;
            }
        out.push(Query { season: Some(e.season), episode: Some(e.number), ..base.clone() });
    }
    let _ = cat;
    out
}

/// The steady search for wanted things, a few each hour: missing first, then
/// upgrades; each one at most once a day (upgrades once a week, the next
/// episode before its air time every 6 hours).
pub async fn search(state: &AppState) -> anyhow::Result<String> {
    if !any_on(state) {
        return Ok("Off".into());
    }
    let budget = state.settings.number("acquire.searches_per_hour").clamp(0, 200) as usize;
    if budget == 0 {
        return Ok("Searching is set to 0 an hour".into());
    }
    let cat = catalog::load(state).await?;
    let searched: HashMap<String, String> = sqlx::query_as("SELECT target, last_search FROM acquire_searched").fetch_all(&state.db).await?.into_iter().collect();
    let now = Utc::now();
    // Missing: once a day; an episode not aired yet (early): every 6 hours,
    // since it may turn up any time now; upgrades: once a week.
    let due = |key: &str, missing: bool, early: bool| match searched.get(key).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()) {
        Some(t) => now - t.with_timezone(&Utc) > if early { TimeDelta::hours(6) } else if missing { TimeDelta::hours(24) } else { TimeDelta::days(7) },
        None => true,
    };
    // Group TV by season so a whole missing season is one search.
    let mut groups: Vec<(bool, String, i64, Vec<i64>)> = Vec::new();
    let mut seasons: HashMap<(i64, i64), (bool, Vec<i64>)> = HashMap::new();
    for (t, e, w) in cat.wanted() {
        if mode(state, &t.kind) == "off" {
            continue;
        }
        let missing = w == Want::Missing;
        match e {
            None => {
                let key = format!("t:{}", t.id);
                if due(&key, missing, false) {
                    groups.push((missing, key, t.id, Vec::new()));
                }
            }
            Some(e) => {
                if due(&format!("e:{}", e.id), missing, !e.aired) {
                    let s = seasons.entry((t.id, e.season)).or_insert((true, Vec::new()));
                    s.0 &= missing;
                    s.1.push(e.id);
                }
            }
        }
    }
    for ((tid, _), (missing, eps)) in seasons {
        groups.push((missing, format!("e:{}", eps[0]), tid, eps));
    }
    groups.sort_by_key(|g| (!g.0, searched.contains_key(&g.1)));
    let (mut done, mut recorded, mut grabbed) = (0, 0, 0);
    for (_, _, tid, eps) in groups.into_iter().take(budget) {
        let (r, g) = search_one(state, &cat, tid, &eps).await?;
        recorded += r;
        grabbed += g;
        done += 1;
    }
    Ok(format!("Searched {done}; {recorded} picks{}", if grabbed > 0 { format!(", {grabbed} downloading") } else { String::new() }))
}

/// Searches for one title's episodes (or a movie), judges what's found and
/// records or grabs the pick. Used by the steady search and for re-searches.
/// Torrentio's releases for these queries (each IMDb id + episode once).
async fn torrentio_for(state: &AppState, queries: &[Query]) -> Vec<Release> {
    let mut asked = std::collections::HashSet::new();
    let mut out = Vec::new();
    for q in queries {
        let Some(imdb) = q.imdb.as_deref().filter(|i| i.starts_with("tt")) else { continue };
        // A season-wide query asks for its first episode: Torrentio lists
        // season packs with every episode of the season.
        let ep = match (q.season, q.episode) {
            (Some(s), Some(e)) => Some((s, e)),
            (Some(s), None) => Some((s, 1)),
            _ => None,
        };
        if !asked.insert((imdb.to_owned(), ep)) {
            continue;
        }
        match indexers::torrentio::search(state, imdb, ep).await {
            Ok(r) => out.extend(r),
            Err(e) => tracing::info!("torrentio for {imdb}: {e:#}"),
        }
    }
    out
}

pub async fn search_one(state: &AppState, cat: &Catalog, tid: i64, eps: &[i64]) -> anyhow::Result<(usize, usize)> {
    let Some(t) = cat.titles.get(&tid) else { return Ok((0, 0)) };
    let ep_refs: Vec<&catalog::Episode> = eps.iter().filter_map(|e| cat.episodes.get(e)).collect();
    let whole_season = ep_refs.len() > 1;
    let queries = queries_for(cat, t, &ep_refs, whole_season);
    let (mut found, _, _) = indexers::search_with(state, &queries, SearchOpts { purpose: Purpose::Automatic, source: "matinee", only: None }).await;
    // Torrentio too (as the Stream button does): an index of many more
    // torrent sites, which often has what the configured indexers don't
    // (a BBC series' new episodes, say). Looked up by IMDb id.
    found.extend(torrentio_for(state, &queries).await);
    let picks = consider(state, cat, found).await;
    let out = act(state, cat, picks, "search").await;
    let keys: Vec<String> = if eps.is_empty() { vec![format!("t:{tid}")] } else { eps.iter().map(|e| format!("e:{e}")).collect() };
    for k in keys {
        sqlx::query("INSERT INTO acquire_searched (target, last_search) VALUES (?, ?) ON CONFLICT (target) DO UPDATE SET last_search = excluded.last_search, searches = searches + 1")
            .bind(k)
            .bind(Utc::now().to_rfc3339())
            .execute(&state.db)
            .await?;
    }
    Ok(out)
}

/// Why a search grabbed nothing: the releases found for these episodes, each
/// judged against the file on the drive (best first): (title, score,
/// accepted, rejections), and the file's own score.
pub async fn explain(state: &AppState, cat: &Catalog, tid: i64, eps: &[i64]) -> anyhow::Result<(Option<i64>, Vec<(String, i64, bool, Vec<String>)>)> {
    let Some(t) = cat.titles.get(&tid) else { return Ok((None, Vec::new())) };
    let Some(profile) = cat.profile(t) else { return Ok((None, Vec::new())) };
    let ep_refs: Vec<&catalog::Episode> = eps.iter().filter_map(|e| cat.episodes.get(e)).collect();
    let queries = queries_for(cat, t, &ep_refs, ep_refs.len() > 1);
    let (mut found, _, _) = indexers::search_with(state, &queries, SearchOpts { purpose: Purpose::Automatic, source: "matinee", only: None }).await;
    found.extend(torrentio_for(state, &queries).await);
    let existing = ep_refs.first().and_then(|e| cat.episode_file_decision(e));
    let mut sources: Vec<Source> = found.iter().cloned().map(indexers::to_source).collect();
    indexers::mark_cached(state, &mut sources).await;
    let runtime = ep_refs.first().and_then(|e| e.runtime).or(t.runtime);
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (r, s) in found.iter().zip(sources) {
        let Some((rt, reps)) = cat.match_release(&r.title) else { continue };
        if rt != tid || !eps.iter().all(|e| reps.contains(e)) || !seen.insert(r.title.clone()) {
            continue;
        }
        let c = Candidate { title: r.title.clone(), size: r.size, kind: if t.kind == "movie" { "movie".into() } else { "series".into() }, runtime, episodes: Some(reps.len() as i64), cached: s.cached, seeders: r.seeders, min_seeders: Some(1), ..Default::default() };
        let mut d = engine::decide(&cat.rules, profile, &c, existing.as_ref());
        if super::queue::blocklisted(state, tid, r).await {
            d.rejections.push("blocklisted".into());
            d.accepted = false;
        }
        out.push((r.title.clone(), d.score, d.accepted, d.rejections));
    }
    out.sort_by_key(|x| -x.1);
    Ok((existing.map(|e| e.score), out))
}

/// Reads what the apps grabbed and sets it next to Matinee's picks.
pub async fn compare(state: &AppState) -> anyhow::Result<String> {
    // Only grabs made since Matinee started picking count.
    let since: Option<String> = sqlx::query_scalar("SELECT MIN(at) FROM acquire_decisions").fetch_one(&state.db).await?;
    let Some(since) = since else { return Ok("No picks yet to compare with".into()) };
    let mut added = 0;
    for app in ["sonarr", "radarr", "sportarr"] {
        let Ok(Some(arr)) = Arr::new(state, app) else { continue };
        let Ok(v) = arr.get("history?page=1&pageSize=200&sortKey=date&sortDirection=descending&eventType=1").await else { continue };
        let records = v.get("records").and_then(Value::as_array).cloned().unwrap_or_default();
        for r in records {
            let id = r.get("id").and_then(Value::as_i64).unwrap_or(0);
            let source_title = r.get("sourceTitle").and_then(Value::as_str).unwrap_or_default().to_owned();
            if id == 0 || source_title.is_empty() {
                continue;
            }
            let (parent, ep) = if app == "radarr" { ("movieId", None) } else { ("seriesId", r.get("episodeId").and_then(Value::as_i64)) };
            if r.get("date").and_then(Value::as_str).unwrap_or_default() < since.as_str() {
                continue;
            }
            // Sportarr leaves seriesId at 0: find the league through the event.
            let pid = r.get(parent).and_then(Value::as_i64).filter(|p| *p > 0);
            let title_id: Option<i64> = match (pid, ep) {
                (Some(pid), _) => sqlx::query_scalar("SELECT id FROM titles WHERE source = ? AND source_id = ?").bind(app).bind(pid).fetch_optional(&state.db).await?,
                (None, Some(e)) => sqlx::query_scalar("SELECT t.id FROM episodes x JOIN titles t ON t.id = x.title_id WHERE t.source = ? AND x.source_id = ?").bind(app).bind(e).fetch_optional(&state.db).await?,
                _ => None,
            };
            let Some(title_id) = title_id else { continue };
            let episode_ids: Vec<i64> = match ep {
                Some(e) => sqlx::query_scalar("SELECT id FROM episodes WHERE title_id = ? AND source_id = ?").bind(title_id).bind(e).fetch_all(&state.db).await?,
                None => Vec::new(),
            };
            let quality = r.pointer("/quality/quality/name").and_then(Value::as_str).unwrap_or_default().to_owned();
            let score = r.get("customFormatScore").and_then(Value::as_i64);
            let n = sqlx::query("INSERT OR IGNORE INTO arr_grabs (app, history_id, at, title_id, episode_ids, release_title, quality, score, indexer) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
                .bind(app)
                .bind(id)
                .bind(r.get("date").and_then(Value::as_str).unwrap_or_default())
                .bind(title_id)
                .bind(serde_json::to_string(&episode_ids).unwrap_or_default())
                .bind(&source_title)
                .bind(super::quality::from_app_name(&quality))
                .bind(score)
                .bind(r.pointer("/data/indexer").and_then(Value::as_str).unwrap_or_default())
                .execute(&state.db)
                .await?
                .rows_affected();
            added += n;
        }
    }
    // Link new grabs to Matinee's pick for the same thing (within a few days).
    let grabs = sqlx::query("SELECT * FROM arr_grabs WHERE decision_id IS NULL").fetch_all(&state.db).await?;
    let mut linked = 0;
    for g in grabs {
        let at: String = g.get("at");
        let t = chrono::DateTime::parse_from_rfc3339(&at).map(|t| t.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
        let eps: Vec<i64> = serde_json::from_str(&g.get::<String, _>("episode_ids")).unwrap_or_default();
        let rows = sqlx::query("SELECT id, episode_ids, release_title, score FROM acquire_decisions WHERE title_id = ? AND at BETWEEN ? AND ? ORDER BY at DESC")
            .bind(g.get::<i64, _>("title_id"))
            .bind((t - TimeDelta::days(3)).to_rfc3339())
            .bind((t + TimeDelta::days(1)).to_rfc3339())
            .fetch_all(&state.db)
            .await?;
        let hit = rows.iter().find(|d| {
            let de: Vec<i64> = serde_json::from_str(&d.get::<String, _>("episode_ids")).unwrap_or_default();
            (de.is_empty() && eps.is_empty()) || de.iter().any(|e| eps.contains(e))
        });
        let Some(d) = hit else { continue };
        let (ours, our_score): (String, i64) = (d.get("release_title"), d.get("score"));
        let theirs: String = g.get("release_title");
        let their_score: Option<i64> = g.get("score");
        let verdict = if crate::indexers::release::normalize(&ours) == crate::indexers::release::normalize(&theirs) {
            "same"
        } else {
            match their_score {
                Some(s) if our_score > s => "better",
                Some(s) if our_score < s => "worse",
                Some(_) => "equal",
                None => "different",
            }
        };
        let did: i64 = d.get("id");
        sqlx::query("UPDATE acquire_decisions SET arr_title = ?, arr_quality = ?, arr_score = ?, arr_at = ?, verdict = ? WHERE id = ?")
            .bind(&theirs)
            .bind(g.get::<String, _>("quality"))
            .bind(their_score)
            .bind(&at)
            .bind(verdict)
            .bind(did)
            .execute(&state.db)
            .await?;
        sqlx::query("UPDATE arr_grabs SET decision_id = ? WHERE id = ?").bind(did).bind(g.get::<i64, _>("id")).execute(&state.db).await?;
        linked += 1;
    }
    Ok(format!("{added} new grabs from the apps, {linked} matched to Matinee's picks"))
}
