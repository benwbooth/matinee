//! Loading and saving the engine's rules, and the first-run setup that
//! reproduces today's `Any` profiles from Sonarr and Radarr exactly.

use super::engine::{Rules, DANGEROUS_TITLE};
use super::quality;
use crate::AppState;
use matinee_core::*;
use sqlx::Row;

pub async fn load(state: &AppState) -> anyhow::Result<QualitySetup> {
    let qualities = sqlx::query("SELECT * FROM quality_defs ORDER BY rank")
        .fetch_all(&state.db)
        .await?
        .iter()
        .map(|r| QualityDef {
            name: r.get("name"),
            title: r.get("title"),
            source: r.get("source"),
            resolution: r.get::<i64, _>("resolution") as u32,
            min_mb_min: r.get("min_mb_min"),
            preferred_mb_min: r.get("preferred_mb_min"),
            max_mb_min: r.get("max_mb_min"),
            rank: r.get("rank"),
        })
        .collect();
    let formats = sqlx::query("SELECT * FROM custom_formats ORDER BY name")
        .fetch_all(&state.db)
        .await?
        .iter()
        .map(|r| CustomFormat { id: r.get("id"), name: r.get("name"), include_in_rename: r.get("include_in_rename"), conditions: serde_json::from_str(&r.get::<String, _>("conditions")).unwrap_or_default() })
        .collect();
    let profiles = sqlx::query("SELECT * FROM quality_profiles ORDER BY name")
        .fetch_all(&state.db)
        .await?
        .iter()
        .map(|r| QualityProfile {
            id: r.get("id"),
            name: r.get("name"),
            kind: r.get("kind"),
            upgrade_allowed: r.get("upgrade_allowed"),
            cutoff: r.get("cutoff"),
            min_format_score: r.get("min_format_score"),
            cutoff_format_score: r.get("cutoff_format_score"),
            min_upgrade_format_score: r.get("min_upgrade_format_score"),
            items: serde_json::from_str(&r.get::<String, _>("items")).unwrap_or_default(),
            scores: serde_json::from_str(&r.get::<String, _>("scores")).unwrap_or_default(),
        })
        .collect();
    let release_profiles = sqlx::query("SELECT * FROM release_profiles ORDER BY name")
        .fetch_all(&state.db)
        .await?
        .iter()
        .map(|r| ReleaseProfile {
            id: r.get("id"),
            name: r.get("name"),
            enabled: r.get("enabled"),
            required: serde_json::from_str(&r.get::<String, _>("required")).unwrap_or_default(),
            ignored: serde_json::from_str(&r.get::<String, _>("ignored")).unwrap_or_default(),
            tags: serde_json::from_str(&r.get::<String, _>("tags")).unwrap_or_default(),
        })
        .collect();
    Ok(QualitySetup { qualities, formats, profiles, release_profiles })
}

pub fn rules(setup: &QualitySetup) -> Rules {
    Rules::new(setup.qualities.clone(), setup.formats.clone(), setup.release_profiles.clone())
}

fn cond(kind: &str, value: &str, required: bool, negate: bool) -> FormatCondition {
    FormatCondition { name: format!("{kind} {value}"), kind: kind.into(), value: value.into(), required, negate, ..Default::default() }
}

/// The formats today's profiles use, with their (TV, movie) scores.
pub fn any_formats() -> Vec<(CustomFormat, i64, i64)> {
    let f = |name: &str, conditions: Vec<FormatCondition>| CustomFormat { name: name.into(), conditions, ..Default::default() };
    vec![
        // Larger than every source score combined but smaller than one resolution step:
        // resolution decides first, the cache breaks ties within a resolution.
        (f("Cached on Premiumize", vec![cond("cached", "", true, false)]), 100_000, 100_000),
        // A file on disk scores as if cached: upgraded to a higher resolution, never sidegraded.
        (f("Already downloaded", vec![cond("library", "", true, false), cond("cached", "", true, true)]), 100_000, 100_000),
        (f("2160p", vec![cond("resolution", "2160", false, false)]), 4_000_000, 4_000_000),
        (f("1080p", vec![cond("resolution", "1080", false, false)]), 3_000_000, 3_000_000),
        (f("720p", vec![cond("resolution", "720", false, false)]), 2_000_000, 2_000_000),
        (f("SD", vec![cond("resolution", "480", false, false), cond("resolution", "576", false, false)]), 1_000_000, 1_000_000),
        (f("Blu-ray", vec![cond("source", "bluray", false, false)]), 300, 300),
        // Sonarr kept WEB at 200, Radarr at 250.
        (f("WEB", vec![cond("source", "web", false, false), cond("source", "webrip", false, false)]), 200, 250),
        (f("HDTV", vec![cond("source", "tv", false, false)]), 100, 100),
        (f("DVD", vec![cond("source", "dvd", false, false)]), 50, 50),
        // A cached 4K CAM still loses to an uncached 720p WEB.
        (f("Low-grade source", vec![cond("source", "cam", false, false), cond("source", "telesync", false, false), cond("source", "telecine", false, false), cond("source", "workprint", false, false)]), 0, -5_000_000),
        (f("Low-grade release", vec![cond("modifier", "regional", false, false), cond("modifier", "screener", false, false), cond("modifier", "brdisk", false, false)]), 0, -5_000_000),
        // 4K WEB over the much larger 4K Blu-ray (300 - 100 < 250).
        (f("Blu-ray 2160p", vec![cond("resolution", "2160", true, false), cond("source", "bluray", true, false)]), 0, -100),
        (f("Reject executable releases", vec![cond("title", DANGEROUS_TITLE, true, false)]), 0, -100_000_000),
    ]
}

/// Matinee's own formats beyond what the apps had, with their (TV, movie)
/// scores. Kept apart so the Sonarr/Radarr parity test compares the apps'
/// formats only; added to existing servers once (seed).
pub fn matinee_formats() -> Vec<(CustomFormat, i64, i64)> {
    let f = |name: &str, conditions: Vec<FormatCondition>| CustomFormat { name: name.into(), conditions, ..Default::default() };
    vec![
        // A WEB Dolby Vision release with no HDR10 picture underneath
        // (profile 5): it plays only after converting it to SDR. Below an
        // HDR10 copy at the same resolution, cached or not (> 100 000), still
        // above the next resolution down (< 1 000 000). Blu-ray Dolby Vision
        // (profile 7) always has HDR10 underneath, named or not: not matched.
        (
            f(DV_ONLY, vec![
                cond("title", r"(?i)(?:^|[\s._\-\[(])(?:DV|DoVi|Dolby[\s._]?Vision)(?:$|[\s._\-\])])", true, false),
                cond("title", r"(?i)(?:^|[\s._\-\[(])HDR", true, true),
                cond("source", "web", false, false),
                cond("source", "webrip", false, false),
            ]),
            -500_000,
            -500_000,
        ),
    ]
}
pub const DV_ONLY: &str = "Dolby Vision without HDR10";

const TV_ALLOWED: &[&str] = &["SDTV", "WEBRip-480p", "WEBDL-480p", "DVD", "Bluray-480p", "Bluray-576p", "HDTV-720p", "HDTV-1080p", "WEBRip-720p", "WEBDL-720p", "Bluray-720p", "WEBRip-1080p", "WEBDL-1080p", "Bluray-1080p", "HDTV-2160p", "WEBRip-2160p", "WEBDL-2160p", "Bluray-2160p"];
const MOVIE_ALLOWED: &[&str] = &["WORKPRINT", "CAM", "TELESYNC", "TELECINE", "REGIONAL", "DVDSCR", "SDTV", "DVD", "DVD-R", "WEBDL-480p", "WEBRip-480p", "Bluray-480p", "Bluray-576p", "HDTV-720p", "WEBDL-720p", "WEBRip-720p", "Bluray-720p", "HDTV-1080p", "WEBDL-1080p", "WEBRip-1080p", "Bluray-1080p", "Remux-1080p", "BR-DISK", "HDTV-2160p", "Bluray-2160p", "Remux-2160p", "WEBDL-2160p", "WEBRip-2160p"];
pub const GROUP: &str = "All allowed (ranked by custom formats)";

/// Today's `Any` profile for one kind: every allowed quality in one group,
/// ranked by custom formats; upgrades stop at a cached WEB 2160p.
pub fn any_profile(kind: &str, format_ids: &[(String, i64)]) -> QualityProfile {
    let allowed = if kind == "movie" { MOVIE_ALLOWED } else { TV_ALLOWED };
    let mut items: Vec<ProfileItem> = quality::builtin()
        .into_iter()
        .filter(|q| !allowed.contains(&q.name.as_str()))
        .map(|q| ProfileItem { name: q.name.clone(), qualities: vec![q.name], allowed: false })
        .collect();
    items.push(ProfileItem { name: GROUP.into(), qualities: allowed.iter().map(|s| (*s).to_owned()).collect(), allowed: true });
    let scores: Vec<(i64, i64)> = any_formats()
        .into_iter()
        .chain(matinee_formats())
        .filter_map(|(f, tv, movie)| {
            let score = if kind == "movie" { movie } else { tv };
            format_ids.iter().find(|(n, _)| *n == f.name).map(|(_, id)| (*id, score))
        })
        .filter(|(_, s)| *s != 0)
        .collect();
    QualityProfile {
        id: 0,
        name: if kind == "movie" { "Any (Movies)".into() } else { "Any (TV)".into() },
        kind: kind.into(),
        upgrade_allowed: true,
        cutoff: GROUP.into(),
        min_format_score: -10_000_000,
        cutoff_format_score: 100_000 + 4_000_000 + if kind == "movie" { 250 } else { 200 },
        min_upgrade_format_score: 1,
        items,
        scores,
    }
}

/// Sportarr's "WEB-2160p (Alternative)": WEB above Blu-ray above HDTV at each
/// resolution, upgrades until WEB 2160p; plus Matinee's "on Premiumize" as the
/// tie-breaker within a rung (Sportarr had no debrid ranking).
pub fn sports_profile(format_ids: &[(String, i64)]) -> QualityProfile {
    let one = |q: &str| ProfileItem { name: q.into(), qualities: vec![q.into()], allowed: true };
    let web = |r: &str| ProfileItem { name: format!("WEB {r}"), qualities: vec![format!("WEBDL-{r}"), format!("WEBRip-{r}")], allowed: true };
    let mut items = vec![
        one("SDTV"), one("DVD"), one("Bluray-480p"), one("Bluray-576p"), web("480p"),
        one("HDTV-720p"), one("Bluray-720p"), web("720p"),
        one("HDTV-1080p"), one("Bluray-1080p"), web("1080p"),
        one("HDTV-2160p"), one("Bluray-2160p"), web("2160p"),
    ];
    let used: Vec<String> = items.iter().flat_map(|i| i.qualities.clone()).collect();
    let mut rest: Vec<ProfileItem> = quality::builtin().into_iter().filter(|q| !used.contains(&q.name)).map(|q| ProfileItem { name: q.name.clone(), qualities: vec![q.name], allowed: false }).collect();
    rest.append(&mut items);
    let cached = format_ids.iter().find(|(n, _)| n == "Cached on Premiumize").map(|(_, id)| (*id, 100_000));
    QualityProfile {
        id: 0,
        name: "Sports (WEB-2160p)".into(),
        kind: "sports".into(),
        upgrade_allowed: true,
        cutoff: "WEB 2160p".into(),
        min_format_score: -10_000_000,
        cutoff_format_score: 0,
        min_upgrade_format_score: 1,
        items: rest,
        scores: cached.into_iter().collect(),
    }
}

/// First run: the built-in qualities, today's formats and profiles, and the
/// executable-release rejection. (Later additions, like the sports profile,
/// are added when missing.)
pub async fn seed(state: &AppState) -> anyhow::Result<()> {
    let have: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM quality_defs").fetch_one(&state.db).await?;
    if have > 0 {
        let sports: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM quality_profiles WHERE kind = 'sports')").fetch_one(&state.db).await?;
        if !sports {
            let ids: Vec<(String, i64)> = sqlx::query_as("SELECT name, id FROM custom_formats").fetch_all(&state.db).await?;
            save_profile(state, &sports_profile(&ids)).await?;
        }
        add_matinee_formats(state).await?;
        return Ok(());
    }
    for q in quality::builtin() {
        sqlx::query("INSERT INTO quality_defs (name, title, source, resolution, min_mb_min, preferred_mb_min, max_mb_min, rank) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&q.name)
            .bind(&q.title)
            .bind(&q.source)
            .bind(q.resolution as i64)
            .bind(q.min_mb_min)
            .bind(q.preferred_mb_min)
            .bind(q.max_mb_min)
            .bind(q.rank)
            .execute(&state.db)
            .await?;
    }
    let mut ids = Vec::new();
    for (f, _, _) in any_formats().into_iter().chain(matinee_formats()) {
        let id: i64 = sqlx::query_scalar("INSERT INTO custom_formats (name, conditions) VALUES (?, ?) RETURNING id").bind(&f.name).bind(serde_json::to_string(&f.conditions)?).fetch_one(&state.db).await?;
        ids.push((f.name, id));
    }
    for kind in ["series", "movie"] {
        save_profile(state, &any_profile(kind, &ids)).await?;
    }
    save_profile(state, &sports_profile(&ids)).await?;
    sqlx::query("INSERT INTO release_profiles (name, required, ignored) VALUES (?, '[]', ?)")
        .bind("Reject executable releases")
        .bind(serde_json::to_string(&vec![format!("/{DANGEROUS_TITLE}/")])?)
        .execute(&state.db)
        .await?;
    Ok(())
}

/// Matinee's own formats on a server seeded before they existed: each one
/// missing by name is created once, with its score in every TV and movie
/// profile. (Deleted or rescored by hand later, it stays that way: only a
/// missing name is added, and its score only where none is set.)
async fn add_matinee_formats(state: &AppState) -> anyhow::Result<()> {
    for (f, tv, movie) in matinee_formats() {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM custom_formats WHERE name = ?)").bind(&f.name).fetch_one(&state.db).await?;
        if exists {
            continue;
        }
        let id: i64 = sqlx::query_scalar("INSERT INTO custom_formats (name, conditions) VALUES (?, ?) RETURNING id").bind(&f.name).bind(serde_json::to_string(&f.conditions)?).fetch_one(&state.db).await?;
        for mut p in load(state).await?.profiles {
            let score = match p.kind.as_str() {
                "series" => tv,
                "movie" => movie,
                _ => continue,
            };
            if score != 0 && !p.scores.iter().any(|(fid, _)| *fid == id) {
                p.scores.push((id, score));
                save_profile(state, &p).await?;
            }
        }
        tracing::info!("added custom format {:?} to the TV and movie profiles", f.name);
    }
    Ok(())
}

pub async fn save_profile(state: &AppState, p: &QualityProfile) -> anyhow::Result<i64> {
    let items = serde_json::to_string(&p.items)?;
    let scores = serde_json::to_string(&p.scores)?;
    let id = if p.id > 0 {
        sqlx::query("UPDATE quality_profiles SET name = ?, kind = ?, upgrade_allowed = ?, cutoff = ?, min_format_score = ?, cutoff_format_score = ?, min_upgrade_format_score = ?, items = ?, scores = ? WHERE id = ?")
            .bind(&p.name)
            .bind(&p.kind)
            .bind(p.upgrade_allowed)
            .bind(&p.cutoff)
            .bind(p.min_format_score)
            .bind(p.cutoff_format_score)
            .bind(p.min_upgrade_format_score)
            .bind(&items)
            .bind(&scores)
            .bind(p.id)
            .execute(&state.db)
            .await?;
        p.id
    } else {
        sqlx::query_scalar("INSERT INTO quality_profiles (name, kind, upgrade_allowed, cutoff, min_format_score, cutoff_format_score, min_upgrade_format_score, items, scores) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id")
            .bind(&p.name)
            .bind(&p.kind)
            .bind(p.upgrade_allowed)
            .bind(&p.cutoff)
            .bind(p.min_format_score)
            .bind(p.cutoff_format_score)
            .bind(p.min_upgrade_format_score)
            .bind(&items)
            .bind(&scores)
            .fetch_one(&state.db)
            .await?
    };
    Ok(id)
}
