//! The library as acquisition sees it: what's monitored, what's on disk, what's
//! wanted (missing, or below the profile's cutoff), and which title and
//! episodes a release name belongs to.

use super::engine::{self, Candidate, Rules};
use super::{quality, store};
use crate::indexers::{release, title_names};
use crate::AppState;
use chrono::{DateTime, NaiveDate, Utc};
use matinee_core::*;
use regex::Regex;
use sqlx::Row;
use std::collections::HashMap;
use std::sync::LazyLock;

static DAILY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b((?:19|20)\d{2})[.\- _](\d{2})[.\- _](\d{2})\b").unwrap());

#[derive(Debug, Clone)]
pub struct Title {
    pub id: i64,
    /// series, movie or sports
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    pub series_type: String,
    pub monitored: bool,
    pub runtime: Option<i64>,
    pub poster: Option<String>,
    pub profile_id: Option<i64>,
    pub imdb: Option<String>,
    pub tvdb: Option<i64>,
    pub tmdb: Option<i64>,
    /// Movies: available (released, like Radarr's "Released").
    pub available: bool,
    /// The title's folder in the library.
    pub path: Option<String>,
    /// A league's card parts followed ("Main Card").
    pub monitored_parts: Option<String>,
}

impl Title {
    /// Its folder, or where a new one goes (root + the naming format).
    pub fn path_or(&self, root: &str, n: &super::naming::Naming) -> String {
        match &self.path {
            Some(p) if !p.is_empty() => p.clone(),
            _ if self.kind == "movie" => {
                let m = super::naming::MovieName { title: &self.title, year: self.year, quality_full: String::new(), release_group: "", imdb: self.imdb.as_deref(), tmdb: self.tmdb, edition: "" };
                format!("{root}/{}", super::naming::movie_folder(n, &m))
            }
            _ => format!("{root}/{}", super::naming::series_folder(n, &self.title, self.year)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Episode {
    pub id: i64,
    pub title_id: i64,
    pub season: i64,
    pub number: i64,
    pub absolute: Option<i64>,
    pub name: String,
    pub air_date: Option<String>,
    pub aired: bool,
    /// Not aired yet, but worth looking for: the episode before it in the
    /// season has aired (or it's due within a week — a premiere, a whole
    /// season at once). Episodes often come out before their listed air time
    /// (Dexter: Resurrection lands on Fridays, listed for Sunday night).
    pub early: bool,
    pub monitored: bool,
    pub runtime: Option<i64>,
    pub file_path: Option<String>,
    /// Sports: Sportarr's event id, the event type and the parts wanted.
    pub event_id: Option<String>,
    pub event_type: Option<String>,
    pub monitored_parts: Option<String>,
}

#[derive(Debug, Clone)]
pub struct File {
    pub title_id: Option<i64>,
    pub episode_id: Option<i64>,
    pub path: String,
    pub size: u64,
    pub quality: String,
    /// Sports: which card part.
    pub part: Option<String>,
    /// The release it was downloaded as, when known: the renamed file
    /// ("…S02E06 - Panic Attack WEBDL-2160p") drops what custom formats look
    /// at ("DV", "HDR", the group), so a DV-only file never scored as one.
    pub release: Option<String>,
}

/// Why something is wanted.
#[derive(Debug, Clone, PartialEq)]
pub enum Want {
    Missing,
    /// Below the cutoff; the file on disk as the engine sees it.
    Upgrade(ReleaseDecision),
}

pub struct Catalog {
    pub titles: HashMap<i64, Title>,
    pub episodes: HashMap<i64, Episode>,
    by_title: HashMap<i64, Vec<i64>>,
    files_by_episode: HashMap<i64, File>,
    files_by_path: HashMap<String, File>,
    files_by_part: HashMap<(i64, String), File>,
    files_by_title: HashMap<i64, File>,
    names: HashMap<String, Vec<i64>>,
    pub setup: QualitySetup,
    pub rules: Rules,
}

fn now_aired(air_utc: Option<&str>, air: Option<&str>, now: DateTime<Utc>) -> bool {
    if let Some(t) = air_utc.and_then(|t| DateTime::parse_from_rfc3339(t).ok()) {
        return t.with_timezone(&Utc) <= now;
    }
    air.and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).is_some_and(|d| d < now.date_naive())
}

fn date_passed(d: Option<&str>, now: DateTime<Utc>, plus_days: i64) -> bool {
    d.and_then(|t| DateTime::parse_from_rfc3339(t).ok().map(|x| x.with_timezone(&Utc)).or_else(|| NaiveDate::parse_from_str(t.get(..10)?, "%Y-%m-%d").ok().and_then(|n| n.and_hms_opt(0, 0, 0)).map(|n| n.and_utc())))
        .is_some_and(|t| t + chrono::TimeDelta::days(plus_days) <= now)
}

pub async fn load(state: &AppState) -> anyhow::Result<Catalog> {
    let now = Utc::now();
    let setup = store::load(state).await?;
    let rules = store::rules(&setup);
    let mut titles = HashMap::new();
    let mut names: HashMap<String, Vec<i64>> = HashMap::new();
    let ids: Vec<(i64, String, String)> = sqlx::query_as("SELECT title_id, kind, value FROM external_ids").fetch_all(&state.db).await?;
    let id_of = |t: i64, k: &str| ids.iter().find(|(x, kk, _)| *x == t && kk == k).map(|(_, _, v)| v.clone());
    for r in sqlx::query("SELECT id, kind, title, original_title, year, series_type, monitored, runtime, poster, quality_profile_id, release_digital, release_physical, in_cinemas, min_availability, path, monitored_parts FROM titles").fetch_all(&state.db).await? {
        let id: i64 = r.get("id");
        let (title, original, year): (String, Option<String>, Option<i64>) = (r.get("title"), r.get("original_title"), r.get("year"));
        for n in title_names(&title, original.as_deref(), year) {
            names.entry(n).or_default().push(id);
        }
        let kind: String = r.get("kind");
        let (digital, physical, cinemas): (Option<String>, Option<String>, Option<String>) = (r.get("release_digital"), r.get("release_physical"), r.get("in_cinemas"));
        // Radarr's minimum availability: announced (always), in cinemas, or
        // released (a digital or disc release, or 90 days after cinemas).
        let min_avail: String = r.get("min_availability");
        let available = kind != "movie"
            || min_avail.eq_ignore_ascii_case("announced")
            || (min_avail.eq_ignore_ascii_case("inCinemas") && (date_passed(cinemas.as_deref(), now, 0) || date_passed(digital.as_deref(), now, 0) || date_passed(physical.as_deref(), now, 0)))
            || date_passed(digital.as_deref(), now, 0)
            || date_passed(physical.as_deref(), now, 0)
            || (digital.is_none() && physical.is_none() && date_passed(cinemas.as_deref(), now, 90))
            || (digital.is_none() && physical.is_none() && cinemas.is_none() && year.is_some_and(|y| y < now.format("%Y").to_string().parse::<i64>().unwrap_or(9999)));
        titles.insert(
            id,
            Title {
                id,
                kind,
                title,
                year,
                series_type: r.get("series_type"),
                monitored: r.get("monitored"),
                runtime: r.get::<Option<i64>, _>("runtime").filter(|x| *x > 0),
                poster: r.get("poster"),
                profile_id: r.get("quality_profile_id"),
                imdb: id_of(id, "imdb"),
                tvdb: id_of(id, "tvdb").and_then(|v| v.parse().ok()),
                tmdb: id_of(id, "tmdb").and_then(|v| v.parse().ok()),
                available,
                path: r.get("path"),
                monitored_parts: r.get("monitored_parts"),
            },
        );
    }
    for (id, norm) in sqlx::query_as::<_, (i64, String)>("SELECT title_id, norm FROM title_aliases").fetch_all(&state.db).await? {
        let list = names.entry(norm.clone()).or_default();
        if !list.contains(&id) {
            list.push(id);
        }
        if let Some(rest) = norm.strip_prefix("the ") {
            names.entry(rest.to_owned()).or_default().push(id);
        }
    }
    let mut episodes = HashMap::new();
    let mut by_title: HashMap<i64, Vec<i64>> = HashMap::new();
    for r in sqlx::query("SELECT id, title_id, season, number, absolute, name, air_date, air_date_utc, monitored, runtime, file_path, event_id, event_type, monitored_parts FROM episodes").fetch_all(&state.db).await? {
        let (air, air_utc): (Option<String>, Option<String>) = (r.get("air_date"), r.get("air_date_utc"));
        let e = Episode {
            id: r.get("id"),
            title_id: r.get("title_id"),
            season: r.get("season"),
            number: r.get("number"),
            absolute: r.get("absolute"),
            name: r.get("name"),
            aired: now_aired(air_utc.as_deref(), air.as_deref(), now),
            early: !now_aired(air_utc.as_deref(), air.as_deref(), now) && now_aired(air_utc.as_deref(), air.as_deref(), now + chrono::TimeDelta::days(7)),
            air_date: air,
            monitored: r.get("monitored"),
            runtime: r.get::<Option<i64>, _>("runtime").filter(|x| *x > 0),
            file_path: r.get("file_path"),
            event_id: r.get("event_id"),
            event_type: r.get("event_type"),
            monitored_parts: r.get("monitored_parts"),
        };
        by_title.entry(e.title_id).or_default().push(e.id);
        episodes.insert(e.id, e);
    }
    // The next episode after an aired one (same season) is early-wanted.
    for ids in by_title.values() {
        let mut eps: Vec<(i64, i64, i64, bool)> = ids.iter().filter_map(|i| episodes.get(i)).filter(|e| e.season > 0).map(|e| (e.season, e.number, e.id, e.aired)).collect();
        eps.sort();
        for w in eps.windows(2) {
            if w[0].0 == w[1].0 && w[0].3 && !w[1].3
                && let Some(e) = episodes.get_mut(&w[1].2) {
                    e.early = true;
                }
        }
    }
    let mut files_by_episode = HashMap::new();
    let mut files_by_title = HashMap::new();
    let mut files_by_path = HashMap::new();
    let mut files_by_part = HashMap::new();
    for r in sqlx::query(
        "SELECT title_id, episode_id, path, size, quality, part,
                (SELECT d.release FROM file_downloads d WHERE d.path = m.path AND d.release IS NOT NULL AND d.release != '' ORDER BY d.at DESC LIMIT 1) AS release
         FROM media_files m WHERE present = 1",
    )
    .fetch_all(&state.db)
    .await?
    {
        // Indexer-site prefixes ("www.UIndex.org    -    ") aren't part of the name.
        let release = r.get::<Option<String>, _>("release").map(|n| n.rsplit("    -    ").next().unwrap_or(&n).trim().to_owned()).filter(|n| !n.is_empty());
        let f = File { title_id: r.get("title_id"), episode_id: r.get("episode_id"), path: r.get("path"), size: r.get::<i64, _>("size") as u64, quality: r.get("quality"), part: r.get("part"), release };
        files_by_path.insert(f.path.clone(), f.clone());
        if let (Some(e), Some(p)) = (f.episode_id, f.part.clone()) {
            files_by_part.insert((e, p), f.clone());
        }
        match (f.episode_id, f.title_id) {
            (Some(e), _) => {
                files_by_episode.insert(e, f);
            }
            (None, Some(t)) => {
                files_by_title.insert(t, f);
            }
            _ => {}
        }
    }
    Ok(Catalog { titles, episodes, by_title, files_by_episode, files_by_path, files_by_part, files_by_title, names, setup, rules })
}

impl Catalog {
    pub fn profile(&self, t: &Title) -> Option<&QualityProfile> {
        t.profile_id.and_then(|id| self.setup.profiles.iter().find(|p| p.id == id)).or_else(|| super::default_profile(&self.setup, &t.kind))
    }

    /// Sports: the card parts wanted for an event ("" = the whole event).
    pub fn wanted_parts(&self, e: &Episode) -> Vec<String> {
        let ty = e.event_type.clone().unwrap_or_else(|| super::sports::event_type(&e.name).to_owned());
        if super::sports::parts_of(&ty).is_empty() {
            return vec![String::new()];
        }
        let league = self.titles.get(&e.title_id).and_then(|t| t.monitored_parts.clone());
        let list = e.monitored_parts.clone().filter(|p| !p.trim().is_empty()).or(league).unwrap_or_else(|| "Main Card".into());
        list.split(',')
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .map(|p| if p.eq_ignore_ascii_case("Full Event") { String::new() } else { p.to_owned() })
            .collect()
    }

    /// The file holding one part of an event (or the whole event).
    pub fn part_file(&self, e: &Episode, part: &str) -> Option<&File> {
        if part.is_empty() {
            return self.episode_file(e).filter(|f| f.part.as_deref().unwrap_or("").is_empty());
        }
        self.files_by_part.get(&(e.id, part.to_owned()))
    }

    /// Is this part of an event wanted?
    pub fn sports_want(&self, e: &Episode, part: &str, any_better: bool) -> Option<Want> {
        let t = self.titles.get(&e.title_id)?;
        if !t.monitored || !e.monitored || !e.aired || !self.wanted_parts(e).iter().any(|p| p == part) {
            return None;
        }
        match self.part_file(e, part) {
            None => Some(Want::Missing),
            Some(f) => self.upgrade(t, f, e.runtime.or(t.runtime), any_better),
        }
    }

    pub fn episodes_of(&self, title_id: i64) -> Vec<&Episode> {
        let mut v: Vec<&Episode> = self.by_title.get(&title_id).into_iter().flatten().filter_map(|id| self.episodes.get(id)).collect();
        v.sort_by_key(|e| (e.season, e.number));
        v
    }

    /// A file on disk, as the engine sees it (scored with "Already downloaded").
    pub fn file_decision(&self, t: &Title, f: &File, runtime: Option<i64>) -> Option<ReleaseDecision> {
        let profile = self.profile(t)?;
        let file_name = f.path.rsplit('/').next().unwrap_or(&f.path);
        let file_name = file_name.rsplit_once('.').map(|(n, _)| n).unwrap_or(file_name);
        let name = f.release.as_deref().unwrap_or(file_name);
        let c = Candidate { title: name.to_owned(), size: f.size, kind: if t.kind == "movie" { "movie".into() } else { "series".into() }, runtime, in_library: true, ..Default::default() };
        let mut d = engine::decide(&self.rules, profile, &c, None);
        // The app's own record of the quality beats reading the file name.
        if !f.quality.is_empty() {
            d.quality = quality::from_app_name(&f.quality);
            d.rank = engine::rank(profile, &d.quality);
        }
        d.meets_cutoff = engine::meets_cutoff(profile, &d);
        Some(d)
    }

    fn episode_file(&self, e: &Episode) -> Option<&File> {
        self.files_by_episode.get(&e.id).or_else(|| e.file_path.as_ref().and_then(|p| self.files_by_path.get(p)))
    }

    /// Is a file worth upgrading? `any_better`: a better score is enough (what
    /// new releases are judged by); otherwise only a quality below the cutoff
    /// rung counts (Sonarr's and Radarr's Wanted › Cutoff Unmet).
    fn upgrade(&self, t: &Title, f: &File, runtime: Option<i64>, any_better: bool) -> Option<Want> {
        let p = self.profile(t)?;
        if !p.upgrade_allowed {
            return None;
        }
        let d = self.file_decision(t, f, runtime)?;
        let below = if any_better { !d.meets_cutoff } else { d.rank < engine::cutoff_rank(p) };
        below.then_some(Want::Upgrade(d))
    }

    /// Is this episode wanted, and why? (See `upgrade` for `any_better`.)
    pub fn episode_want_with(&self, e: &Episode, any_better: bool) -> Option<Want> {
        let t = self.titles.get(&e.title_id)?;
        if t.kind == "sports" {
            return self.wanted_parts(e).iter().find_map(|p| self.sports_want(e, p, any_better));
        }
        if !t.monitored || !e.monitored || !(e.aired || (e.early && e.season > 0)) {
            return None;
        }
        // (Out early with a file already: upgrades are judged like any
        // other episode's. "Only while there's no file" kept a DV-only copy
        // of an episode listed for three days later from being replaced.)
        match self.episode_file(e) {
            None => Some(Want::Missing),
            Some(f) => self.upgrade(t, f, e.runtime.or(t.runtime), any_better),
        }
    }

    pub fn movie_want_with(&self, t: &Title, any_better: bool) -> Option<Want> {
        if !t.available {
            return None;
        }
        self.movie_want_any(t, any_better)
    }

    /// Also when it isn't out yet (Radarr's Wanted page lists those too).
    fn movie_want_any(&self, t: &Title, any_better: bool) -> Option<Want> {
        if t.kind != "movie" || !t.monitored {
            return None;
        }
        match self.files_by_title.get(&t.id) {
            None => Some(Want::Missing),
            Some(f) => self.upgrade(t, f, t.runtime, any_better),
        }
    }

    pub fn movie_file(&self, title_id: i64) -> Option<&File> {
        self.files_by_title.get(&title_id)
    }

    pub fn episode_path(&self, e: &Episode) -> Option<String> {
        self.episode_file(e).map(|f| f.path.clone())
    }

    /// The file holding an episode, as the engine sees it (monitored or not).
    pub fn episode_file_decision(&self, e: &Episode) -> Option<ReleaseDecision> {
        let t = self.titles.get(&e.title_id)?;
        let f = self.episode_file(e)?;
        self.file_decision(t, f, e.runtime.or(t.runtime))
    }

    /// For judging new releases: a better score is an upgrade.
    pub fn episode_want(&self, e: &Episode) -> Option<Want> {
        self.episode_want_with(e, true)
    }

    pub fn movie_want(&self, t: &Title) -> Option<Want> {
        self.movie_want_with(t, true)
    }

    /// Everything wanted (the Wanted page and the steady search): missing,
    /// and qualities below the cutoff rung; movies also below the cutoff
    /// format score (the movie profile's cutoff rung is "All allowed", so 4K
    /// is only wanted by score: a 1080p file never got searched for an
    /// upgrade, only RSS could catch a 4K posted after it).
    pub fn wanted(&self) -> Vec<(&Title, Option<&Episode>, Want)> {
        self.wanted_list(false)
    }

    /// `unreleased`: also monitored movies that aren't out yet (listed, never searched).
    pub fn wanted_list(&self, unreleased: bool) -> Vec<(&Title, Option<&Episode>, Want)> {
        let mut out = Vec::new();
        for t in self.titles.values() {
            if t.kind == "movie" {
                if let Some(w) = if unreleased { self.movie_want_any(t, true) } else { self.movie_want_with(t, true) } {
                    out.push((t, None, w));
                }
            } else {
                for e in self.episodes_of(t.id) {
                    if let Some(w) = self.episode_want_with(e, false) {
                        out.push((t, Some(e), w));
                    }
                }
            }
        }
        out
    }

    /// Which title (and episodes) a release name is for.
    pub fn match_release(&self, release_title: &str) -> Option<(i64, Vec<i64>)> {
        // Sports first: their names have no SxxEyy.
        for t in self.titles.values().filter(|t| t.kind == "sports") {
            let eps = self.episodes_of(t.id);
            let events: Vec<super::sports::Event> = eps.iter().map(|e| super::sports::Event { id: e.id, title: &e.name, date: e.air_date.as_deref() }).collect();
            if let Some(ev) = super::sports::match_event(release_title, &t.title, &events) {
                return Some((t.id, vec![ev.id]));
            }
        }
        let p = release::parse(release_title);
        let mut ids: Vec<i64> = self.names.get(&p.name).cloned().unwrap_or_default();
        if let Some(y) = p.year
            && let Some(more) = self.names.get(&format!("{} {y}", p.name)) {
                ids.extend(more);
            }
        ids.sort();
        ids.dedup();
        let is_tv = p.season.is_some() || !p.episodes.is_empty() || p.absolute.is_some() || DAILY.is_match(release_title);
        let mut found: Vec<&Title> = ids.iter().filter_map(|i| self.titles.get(i)).filter(|t| t.kind != "sports" && (t.kind == "movie") != is_tv).collect();
        if found.len() > 1
            && let Some(y) = p.year {
                found.sort_by_key(|t| t.year.map(|ty| (ty - y).abs()).unwrap_or(99));
                found.truncate(1);
            }
        let t = *found.first()?;
        if t.kind == "movie" {
            if let (Some(y), Some(ty)) = (p.year, t.year)
                && (y - ty).abs() > 1 {
                    return None;
                }
            return Some((t.id, Vec::new()));
        }
        let eps = self.episodes_of(t.id);
        let picked: Vec<i64> = if let Some(s) = p.season {
            if p.pack || p.episodes.is_empty() {
                let last = p.season_to.unwrap_or(s);
                eps.iter().filter(|e| e.season >= s && e.season <= last && e.season > 0).map(|e| e.id).collect()
            } else {
                eps.iter().filter(|e| e.season == s && p.episodes.contains(&e.number)).map(|e| e.id).collect()
            }
        } else if let Some(a) = p.absolute {
            eps.iter().filter(|e| e.absolute == Some(a)).map(|e| e.id).collect()
        } else if let Some(c) = DAILY.captures(release_title) {
            let date = format!("{}-{}-{}", &c[1], &c[2], &c[3]);
            eps.iter().filter(|e| e.air_date.as_deref() == Some(date.as_str())).map(|e| e.id).collect()
        } else {
            Vec::new()
        };
        (!picked.is_empty()).then_some((t.id, picked))
    }
}
