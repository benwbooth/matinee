//! Importing a finished download into the library: pick the video files,
//! leave out samples, match each file to its episodes, check it's still an
//! upgrade, then hardlink it (copy across drives) to the name the library
//! uses, replacing the old file. A download with a program in it, or with no
//! video at all, is refused outright; a broken mount is never blamed on the
//! download.

use super::catalog::{Catalog, Episode};
use super::engine::{self, Candidate};
use super::{naming, quality};
use crate::indexers::release;
use crate::AppState;
use chrono::Utc;
use matinee_core::ReleaseDecision;
use std::path::{Path, PathBuf};

pub const VIDEO: &[&str] = &["avi", "divx", "flv", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "ts", "webm", "wmv"];
/// Never in a real release: a program wearing a video's name.
pub const DANGEROUS: &[&str] = &["bat", "cmd", "com", "exe", "lnk", "msi", "ps1", "scr", "sh", "vbs"];
/// No unpacker by design: an archive only ever hides one of the above.
pub const ARCHIVE: &[&str] = &["7z", "arj", "cab", "lzh", "rar", "zip", "zipx"];

/// Why a download can't be imported.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// A program among the files: refuse at once.
    Dangerous(String),
    /// Nothing to watch (only archives, text, images): refuse at once.
    NoVideo(String),
    /// The download folder's drive looks unmounted: never act on it.
    DeadMount(String),
    /// Videos, but none for this title's episodes.
    Unmatched(String),
    /// What's on disk is as good or better now.
    NotUpgrade(String),
    Other(String),
}

impl Problem {
    /// Refuse straight away (no grace period).
    pub fn immediate(&self) -> bool {
        matches!(self, Problem::Dangerous(_) | Problem::NoVideo(_))
    }

    pub fn text(&self) -> String {
        match self {
            Problem::Dangerous(s) => format!("Has a program in it ({s})"),
            Problem::NoVideo(s) => format!("No video in it ({s})"),
            Problem::DeadMount(s) => format!("The download drive looks unmounted ({s}); waiting"),
            Problem::Unmatched(s) | Problem::NotUpgrade(s) | Problem::Other(s) => s.clone(),
        }
    }
}

/// One file to bring in.
#[derive(Debug, Clone)]
pub struct Planned {
    pub src: PathBuf,
    pub dest: PathBuf,
    pub title_id: i64,
    pub episode_ids: Vec<i64>,
    pub quality: String,
    pub size: u64,
    /// Files on disk it replaces.
    pub replaces: Vec<String>,
    /// Sports: the card part ("Main Card") and its number (pt3).
    pub part: Option<String>,
    pub part_number: Option<i64>,
}

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64)>) -> std::io::Result<()> {
    if dir.is_file() {
        out.push((dir.to_owned(), dir.metadata()?.len()));
        return Ok(());
    }
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let m = e.metadata()?;
        if m.is_dir() {
            walk(&p, out)?;
        } else if m.is_file() {
            out.push((p, m.len()));
        }
    }
    Ok(())
}

/// The janitor's dead-mount guard: the path is missing and so is its parent
/// (or the parent is empty): the drive isn't there, the download may be fine.
pub fn dead_mount(path: &Path) -> bool {
    if path.exists() {
        return false;
    }
    match path.parent() {
        Some(parent) => !parent.exists() || std::fs::read_dir(parent).map(|mut d| d.next().is_none()).unwrap_or(true),
        None => true,
    }
}

fn is_sample(p: &Path, size: u64, largest: u64) -> bool {
    let name = p.to_string_lossy().to_lowercase();
    let word = regex::Regex::new(r"(^|[^a-z])sample([^a-z]|$)").unwrap();
    (word.is_match(&name) && size < largest) || (largest > 0 && size * 20 < largest)
}

fn episodes_for_file(cat: &Catalog, title_id: i64, file: &Path, grabbed: &[i64], only_file: bool) -> Vec<i64> {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let eps: Vec<&Episode> = cat.episodes_of(title_id);
    let p = release::parse(&stem.replace(['_'], " "));
    let mut ids: Vec<i64> = if let Some(s) = p.season {
        if p.episodes.is_empty() {
            Vec::new()
        } else {
            eps.iter().filter(|e| e.season == s && p.episodes.contains(&e.number)).map(|e| e.id).collect()
        }
    } else if let Some(a) = p.absolute {
        eps.iter().filter(|e| e.absolute == Some(a)).map(|e| e.id).collect()
    } else {
        Vec::new()
    };
    if ids.is_empty() && only_file {
        ids = grabbed.to_vec();
    }
    // Only what was grabbed (a pack's extra episodes are left alone).
    if !grabbed.is_empty() {
        ids.retain(|e| grabbed.contains(e));
    }
    ids
}

fn library_root(state: &AppState, kind: &str) -> String {
    state.settings.text(if kind == "movie" { "naming.movie_root" } else { "naming.tv_root" }).trim_end_matches('/').to_owned()
}

/// Works out what to import from a finished download (nothing is touched).
pub fn plan(state: &AppState, cat: &Catalog, title_id: i64, grabbed: &[i64], release_title: &str, src: &Path) -> Result<Vec<Planned>, Problem> {
    if dead_mount(src) {
        return Err(Problem::DeadMount(src.display().to_string()));
    }
    if !src.exists() {
        return Err(Problem::Other(format!("The download is gone from {}", src.display())));
    }
    let t = cat.titles.get(&title_id).ok_or_else(|| Problem::Other("That title is no longer in the library".into()))?;
    let mut files = Vec::new();
    walk(src, &mut files).map_err(|e| Problem::Other(format!("Can't read the download: {e}")))?;
    if let Some((p, _)) = files.iter().find(|(p, _)| DANGEROUS.contains(&ext(p).as_str())) {
        return Err(Problem::Dangerous(p.file_name().unwrap_or_default().to_string_lossy().into_owned()));
    }
    let videos: Vec<(PathBuf, u64)> = files.iter().filter(|(p, _)| VIDEO.contains(&ext(p).as_str())).cloned().collect();
    if videos.is_empty() {
        let archive = files.iter().any(|(p, _)| ARCHIVE.contains(&ext(p).as_str()));
        return Err(Problem::NoVideo(if archive { "only an archive".into() } else if files.is_empty() { "empty".into() } else { "no video files".into() }));
    }
    let largest = videos.iter().map(|(_, s)| *s).max().unwrap_or(0);
    let videos: Vec<(PathBuf, u64)> = videos.into_iter().filter(|(p, s)| !is_sample(p, *s, largest)).collect();
    let n = naming::Naming::from_settings(state);
    let rename = state.settings.bool("naming.rename");
    let rel = release::parse(release_title);
    let q_release = quality::parse_for(release_title, if t.kind == "movie" { "movie" } else { "series" });
    let proper = regex::Regex::new(r"(?i)\bPROPER\b").unwrap().is_match(release_title);
    let repack = regex::Regex::new(r"(?i)\b(REPACK|RERIP)\b").unwrap().is_match(release_title);
    let base = t.path_or(&library_root(state, &t.kind), &n);
    let profile = cat.profile(t).ok_or_else(|| Problem::Other("No quality profile".into()))?;
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    if t.kind == "movie" {
        let (p, size) = videos.iter().max_by_key(|(_, s)| *s).cloned().ok_or_else(|| Problem::NoVideo("no video files".into()))?;
        let q = if q_release.name == "Unknown" { quality::parse_for(&p.to_string_lossy(), "movie").name } else { q_release.name.clone() };
        let replaces: Vec<String> = cat.movie_file(t.id).map(|f| f.path.clone()).into_iter().collect();
        if let Some(existing) = cat.movie_file(t.id).and_then(|f| cat.file_decision(t, f, t.runtime))
            && !is_upgrade(cat, t, profile, release_title, &q, size, &existing) {
                return Err(Problem::NotUpgrade("The movie on disk is as good or better now".into()));
            }
        let name = if rename {
            let m = naming::MovieName { title: &t.title, year: t.year, quality_full: naming::quality_full(&q, "movie", proper, repack), release_group: &rel.group, imdb: t.imdb.as_deref(), tmdb: t.tmdb, edition: "" };
            format!("{}.{}", naming::movie_file(&n, &m), ext(&p))
        } else {
            p.file_name().unwrap_or_default().to_string_lossy().into_owned()
        };
        out.push(Planned { dest: PathBuf::from(&base).join(name), src: p, title_id, episode_ids: Vec::new(), quality: q, size, replaces, part: None, part_number: None });
        return Ok(out);
    }
    if t.kind == "sports" {
        // One event (the one grabbed), one part: the biggest video.
        let e = grabbed.first().and_then(|id| cat.episodes.get(id)).ok_or_else(|| Problem::Unmatched("No event for this download".into()))?;
        let (p, size) = videos.iter().max_by_key(|(_, s)| *s).cloned().ok_or_else(|| Problem::NoVideo("no video files".into()))?;
        let part = super::sports::part_of_release(release_title);
        let ty = e.event_type.clone().unwrap_or_else(|| super::sports::event_type(&e.name).to_owned());
        let part_number = super::sports::part_number(&ty, part);
        let q = if q_release.name == "Unknown" { quality::parse_for(&p.to_string_lossy(), "series").name } else { q_release.name.clone() };
        let existing = cat.part_file(e, part);
        if let Some(d) = existing.and_then(|f| cat.file_decision(t, f, e.runtime.or(t.runtime)))
            && !is_upgrade(cat, t, profile, release_title, &q, size, &d) {
                return Err(Problem::NotUpgrade(format!("The {} on disk is as good or better now", if part.is_empty() { "event" } else { part })));
            }
        let sn = super::sports::SportsNaming::from_settings(state);
        let name = if rename {
            let n = super::sports::EventName { league: &t.title, season: e.season, episode: e.number, part_number, event_title: &e.name, quality_full: naming::quality_full(&q, "series", proper, repack), event_id: e.event_id.as_deref() };
            format!("{}.{}", super::sports::event_file(&sn, &n), ext(&p))
        } else {
            p.file_name().unwrap_or_default().to_string_lossy().into_owned()
        };
        out.push(Planned {
            dest: PathBuf::from(&base).join(super::sports::season_folder(&sn, e.season)).join(name),
            src: p,
            title_id,
            episode_ids: vec![e.id],
            quality: q,
            size,
            replaces: existing.map(|f| f.path.clone()).into_iter().collect(),
            part: (!part.is_empty()).then(|| part.to_owned()),
            part_number,
        });
        return Ok(out);
    }
    let only_file = videos.len() == 1;
    for (p, size) in &videos {
        let eps = episodes_for_file(cat, title_id, p, grabbed, only_file);
        if eps.is_empty() {
            continue;
        }
        let file_q = quality::parse_for(&p.to_string_lossy(), "series");
        // The release's quality, unless it doesn't say (then the file's).
        let q = if q_release.name == "Unknown" { file_q.name } else { q_release.name.clone() };
        let mut ep_rows: Vec<&Episode> = eps.iter().filter_map(|e| cat.episodes.get(e)).collect();
        ep_rows.sort_by_key(|e| (e.season, e.number));
        // Every file it replaces must be worse.
        let existing: Vec<(String, ReleaseDecision)> = ep_rows
            .iter()
            .filter_map(|e| Some((cat.episode_path(e)?, cat.episode_file_decision(e)?)))
            .collect();
        if existing.iter().any(|(_, d)| !is_upgrade(cat, t, profile, release_title, &q, *size, d)) {
            skipped.push(p.file_name().unwrap_or_default().to_string_lossy().into_owned());
            continue;
        }
        let season = ep_rows.first().map(|e| e.season).unwrap_or(1);
        let name = if rename {
            let e = naming::EpisodeName {
                series_title: &t.title,
                series_year: t.year,
                series_type: &t.series_type,
                episodes: ep_rows.iter().map(|e| (e.season, e.number, e.name.as_str(), e.air_date.as_deref(), e.absolute)).collect(),
                quality_full: naming::quality_full(&q, "series", proper, repack),
                release_group: &rel.group,
            };
            format!("{}.{}", naming::episode_file(&n, &e), ext(p))
        } else {
            p.file_name().unwrap_or_default().to_string_lossy().into_owned()
        };
        let mut replaces: Vec<String> = existing.into_iter().map(|(path, _)| path).collect();
        replaces.dedup();
        out.push(Planned {
            src: p.clone(),
            dest: PathBuf::from(&base).join(naming::season_folder(&n, season)).join(name),
            title_id,
            episode_ids: ep_rows.iter().map(|e| e.id).collect(),
            quality: q,
            size: *size,
            replaces,
            part: None,
            part_number: None,
        });
    }
    if out.is_empty() {
        return Err(if skipped.is_empty() {
            Problem::Unmatched(format!("None of the {} video files is for {}", videos.len(), t.title))
        } else {
            Problem::NotUpgrade(format!("What's on disk is as good or better ({})", skipped.join(", ")))
        });
    }
    Ok(out)
}

fn is_upgrade(cat: &Catalog, t: &super::catalog::Title, profile: &matinee_core::QualityProfile, release_title: &str, q: &str, size: u64, existing: &ReleaseDecision) -> bool {
    let c = Candidate { title: release_title.to_owned(), size, kind: if t.kind == "movie" { "movie".into() } else { "series".into() }, in_library: true, ..Default::default() };
    let mut d = engine::decide(&cat.rules, profile, &c, None);
    d.quality = q.to_owned();
    d.rank = engine::rank(profile, q);
    d.rank > existing.rank || (d.rank == existing.rank && d.score >= existing.score + profile.min_upgrade_format_score.max(1))
}

/// Hardlinks (or copies) the files into place and records them.
pub async fn apply(state: &AppState, plans: &[Planned], release_title: &str) -> anyhow::Result<usize> {
    let group = release::parse(release_title).group;
    let now = Utc::now().to_rfc3339();
    for p in plans {
        if let Some(dir) = p.dest.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        // Old files out first (one may have the very same name).
        for old in &p.replaces {
            if Path::new(old) != p.src.as_path() {
                // Into the recycle bin when there is one (Sonarr/Radarr's upgrade behaviour).
                crate::retention::discard(state, old, &format!("Replaced by {release_title}"), false)
                    .await
                    .map_err(|e| anyhow::anyhow!("couldn't remove the old file {old}: {e:#}"))?;
            }
            sqlx::query("UPDATE media_files SET present = 0 WHERE path = ?").bind(old).execute(&state.db).await?;
        }
        if p.dest.exists() {
            tokio::fs::remove_file(&p.dest).await?;
        }
        // A hardlink keeps the download seeding at no extra space; across drives, a copy.
        if std::fs::hard_link(&p.src, &p.dest).is_err() {
            tokio::fs::copy(&p.src, &p.dest).await?;
        }
        let dest = p.dest.to_string_lossy().into_owned();
        sqlx::query(
            "INSERT INTO media_files (title_id, episode_id, path, size, quality, release_group, added_at, present, part, part_number) VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?, ?)
             ON CONFLICT (path) DO UPDATE SET title_id = excluded.title_id, episode_id = excluded.episode_id, size = excluded.size, quality = excluded.quality,
                release_group = excluded.release_group, added_at = excluded.added_at, present = 1, probe = NULL, duration_secs = NULL, part = excluded.part, part_number = excluded.part_number",
        )
        .bind(p.title_id)
        .bind(p.episode_ids.first())
        .bind(&dest)
        .bind(p.size as i64)
        .bind(&p.quality)
        .bind(&group)
        .bind(&now)
        .bind(&p.part)
        .bind(p.part_number)
        .execute(&state.db)
        .await?;
        // A card part is one of several files for the event: no single file_path.
        for e in p.episode_ids.iter().filter(|_| p.part.is_none()) {
            sqlx::query("UPDATE episodes SET file_path = ? WHERE id = ?").bind(&dest).bind(e).execute(&state.db).await?;
        }
    }
    Ok(plans.len())
}
