//! Acquisition (phase 7): the decision engine, its rules (qualities, custom
//! formats, quality profiles, release profiles) and the Quality tab's API.

pub mod catalog;
pub mod engine;
pub mod importer;
pub mod manual;
pub mod metadata;
pub mod leagues;
pub mod movies;
pub mod series;
pub mod naming;
pub mod quality;
pub mod queue;
pub mod sports;
pub mod store;
pub mod sync;

use crate::auth::Owner;
use crate::error::{bad, AppError, AppResult};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use matinee_core::*;
use serde::Deserialize;
use serde_json::Value;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/quality", get(setup))
        .route("/api/quality/qualities", put(save_qualities))
        .route("/api/quality/formats", post(create_format))
        .route("/api/quality/formats/import", post(import_formats))
        .route("/api/quality/formats/{id}", put(update_format).delete(delete_format))
        .route("/api/quality/profiles", post(create_profile))
        .route("/api/quality/profiles/{id}", put(update_profile).delete(delete_profile))
        .route("/api/quality/release-profiles", post(create_release_profile))
        .route("/api/quality/release-profiles/{id}", put(update_release_profile).delete(delete_release_profile))
        .route("/api/quality/try", post(try_release))
        .route("/api/acquire/wanted", get(wanted))
        .route("/api/acquire/shadow", get(shadow))
        .route("/api/acquire/summary", get(summary))
        .route("/api/acquire/run/{job}", post(run_now))
        .route("/api/acquire/naming-check", get(naming_check))
        .merge(metadata::routes())
        .merge(manual::routes())
        .merge(queue::routes())
        .merge(movies::routes())
        .merge(series::routes())
}

/// Called at startup.
pub async fn start(state: &AppState) {
    if let Err(e) = store::seed(state).await {
        tracing::warn!("couldn't set up the quality profiles: {e:#}");
    }
}

async fn setup(State(state): State<AppState>, _: Owner) -> AppResult<Json<QualitySetup>> {
    Ok(Json(store::load(&state).await?))
}

async fn save_qualities(State(state): State<AppState>, _: Owner, Json(list): Json<Vec<QualityDef>>) -> AppResult<StatusCode> {
    for q in list {
        if q.min_mb_min < 0.0 || q.max_mb_min.is_some_and(|m| m < q.min_mb_min) {
            return Err(bad(format!("{}: the largest size must be bigger than the smallest", q.name)));
        }
        sqlx::query("UPDATE quality_defs SET title = ?, min_mb_min = ?, preferred_mb_min = ?, max_mb_min = ? WHERE name = ?")
            .bind(if q.title.trim().is_empty() { q.name.clone() } else { q.title.trim().to_owned() })
            .bind(q.min_mb_min)
            .bind(q.preferred_mb_min)
            .bind(q.max_mb_min.filter(|m| *m > 0.0))
            .bind(&q.name)
            .execute(&state.db)
            .await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

fn check_format(f: &CustomFormat) -> AppResult<()> {
    if f.name.trim().is_empty() {
        return Err(bad("Give the format a name."));
    }
    if f.conditions.is_empty() {
        return Err(bad("Add at least one condition."));
    }
    for c in &f.conditions {
        if matches!(c.kind.as_str(), "title" | "group") && regex::Regex::new(&c.value).is_err() {
            return Err(bad(format!("{}: that pattern isn't a valid regular expression", if c.name.is_empty() { &c.value } else { &c.name })));
        }
    }
    Ok(())
}

async fn create_format(State(state): State<AppState>, _: Owner, Json(f): Json<CustomFormat>) -> AppResult<Json<i64>> {
    check_format(&f)?;
    let id: i64 = sqlx::query_scalar("INSERT INTO custom_formats (name, include_in_rename, conditions) VALUES (?, ?, ?) RETURNING id")
        .bind(f.name.trim())
        .bind(f.include_in_rename)
        .bind(serde_json::to_string(&f.conditions).map_err(anyhow::Error::from)?)
        .fetch_one(&state.db)
        .await
        .map_err(|_| bad("A format with that name exists."))?;
    Ok(Json(id))
}

async fn update_format(State(state): State<AppState>, _: Owner, Path(id): Path<i64>, Json(f): Json<CustomFormat>) -> AppResult<StatusCode> {
    check_format(&f)?;
    sqlx::query("UPDATE custom_formats SET name = ?, include_in_rename = ?, conditions = ? WHERE id = ?")
        .bind(f.name.trim())
        .bind(f.include_in_rename)
        .bind(serde_json::to_string(&f.conditions).map_err(anyhow::Error::from)?)
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_format(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM custom_formats WHERE id = ?").bind(id).execute(&state.db).await?;
    // Drop its scores from every profile.
    for mut p in store::load(&state).await?.profiles {
        if p.scores.iter().any(|(f, _)| *f == id) {
            p.scores.retain(|(f, _)| *f != id);
            store::save_profile(&state, &p).await?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ImportQuery {
    /// sonarr or radarr: TRaSH's files are per app (their source numbers differ).
    #[serde(default)]
    app: String,
}

/// Sonarr's and Radarr's numbers for sources, flags and languages.
fn source_name(app: &str, n: i64) -> Option<(&'static str, &'static str)> {
    if app == "radarr" {
        Some(match n {
            1 => ("source", "cam"),
            2 => ("source", "telesync"),
            3 => ("source", "telecine"),
            4 => ("source", "workprint"),
            5 => ("source", "dvd"),
            6 => ("source", "tv"),
            7 => ("source", "web"),
            8 => ("source", "webrip"),
            9 => ("source", "bluray"),
            _ => return None,
        })
    } else {
        Some(match n {
            1 => ("source", "tv"),
            2 => ("modifier", "rawhd"),
            3 => ("source", "web"),
            4 => ("source", "webrip"),
            5 => ("source", "dvd"),
            6 => ("source", "bluray"),
            7 => ("modifier", "remux"),
            _ => return None,
        })
    }
}

fn language_name(n: i64) -> &'static str {
    ["Unknown", "English", "French", "Spanish", "German", "Italian", "Danish", "Dutch", "Japanese", "Icelandic", "Chinese", "Russian", "Polish", "Vietnamese", "Swedish", "Norwegian", "Finnish", "Turkish", "Portuguese", "Flemish", "Greek", "Korean", "Hungarian", "Hebrew", "Lithuanian", "Czech", "Hindi", "Romanian", "Thai", "Bulgarian"]
        .get(n as usize)
        .copied()
        .unwrap_or("Unknown")
}

fn flag_name(app: &str, n: i64) -> &'static str {
    if app == "radarr" {
        match n {
            1 => "freeleech",
            2 => "halfleech",
            4 => "doubleupload",
            32 | 64 | 2048 => "internal",
            128 => "scene",
            _ => "other",
        }
    } else {
        match n {
            1 => "freeleech",
            2 => "halfleech",
            4 => "doubleupload",
            8 => "internal",
            16 => "scene",
            _ => "other",
        }
    }
}

/// One Sonarr/Radarr/TRaSH custom format (JSON) as Matinee's.
fn convert_format(app: &str, v: &Value) -> Option<CustomFormat> {
    let name = v.get("name")?.as_str()?.to_owned();
    let mut conditions = Vec::new();
    for s in v.get("specifications")?.as_array()? {
        let field = |k: &str| -> Option<Value> {
            match s.get("fields")? {
                Value::Object(m) => m.get(k).cloned(),
                Value::Array(a) => a.iter().find(|f| f.get("name").and_then(Value::as_str) == Some(k)).and_then(|f| f.get("value").cloned()),
                _ => None,
            }
        };
        let num = |k: &str| field(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok())));
        let text = |k: &str| field(k).and_then(|x| x.as_str().map(str::to_owned));
        let (kind, value, min, max) = match s.get("implementation")?.as_str()? {
            "ReleaseTitleSpecification" | "EditionSpecification" => ("title".to_owned(), text("value")?, None, None),
            "ReleaseGroupSpecification" => ("group".into(), text("value")?, None, None),
            "LanguageSpecification" => ("language".into(), language_name(num("value")?).into(), None, None),
            "SourceSpecification" => {
                let (k, v) = source_name(app, num("value")?)?;
                (k.into(), v.into(), None, None)
            }
            "ResolutionSpecification" => ("resolution".into(), num("value")?.to_string(), None, None),
            "QualityModifierSpecification" => ("modifier".into(), ["", "regional", "screener", "rawhd", "brdisk", "remux"].get(num("value")? as usize)?.to_string(), None, None),
            "SizeSpecification" => ("size".into(), String::new(), field("min").and_then(|x| x.as_f64()), field("max").and_then(|x| x.as_f64())),
            "IndexerFlagSpecification" => ("flag".into(), flag_name(app, num("value")?).into(), None, None),
            "ReleaseTypeSpecification" => ("release_type".into(), ["", "single", "multi", "pack"].get(num("value")? as usize)?.to_string(), None, None),
            _ => continue,
        };
        conditions.push(FormatCondition {
            name: s.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
            kind,
            value,
            min,
            max,
            negate: s.get("negate").and_then(Value::as_bool).unwrap_or(false),
            required: s.get("required").and_then(Value::as_bool).unwrap_or(false),
        });
    }
    (!conditions.is_empty()).then(|| CustomFormat { id: 0, name, include_in_rename: v.get("includeCustomFormatWhenRenaming").and_then(Value::as_bool).unwrap_or(false), conditions })
}

/// Imports custom formats exported from Sonarr/Radarr or TRaSH's guides (one or a list).
async fn import_formats(State(state): State<AppState>, _: Owner, q: Query<ImportQuery>, Json(v): Json<Value>) -> AppResult<Json<String>> {
    let app = if q.app == "radarr" { "radarr" } else { "sonarr" };
    let list = match v {
        Value::Array(a) => a,
        one => vec![one],
    };
    let (mut added, mut updated, mut skipped) = (0, 0, 0);
    for v in &list {
        let Some(f) = convert_format(app, v) else {
            skipped += 1;
            continue;
        };
        let conditions = serde_json::to_string(&f.conditions).map_err(anyhow::Error::from)?;
        let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM custom_formats WHERE name = ?").bind(&f.name).fetch_optional(&state.db).await?;
        match existing {
            Some(id) => {
                sqlx::query("UPDATE custom_formats SET include_in_rename = ?, conditions = ? WHERE id = ?").bind(f.include_in_rename).bind(conditions).bind(id).execute(&state.db).await?;
                updated += 1;
            }
            None => {
                sqlx::query("INSERT INTO custom_formats (name, include_in_rename, conditions) VALUES (?, ?, ?)").bind(&f.name).bind(f.include_in_rename).bind(conditions).execute(&state.db).await?;
                added += 1;
            }
        }
    }
    if added + updated == 0 {
        return Err(bad("Nothing in that JSON looked like a custom format."));
    }
    Ok(Json(format!("Imported {added} new and {updated} changed formats{}", if skipped > 0 { format!(" ({skipped} skipped)") } else { String::new() })))
}

fn check_profile(p: &QualityProfile) -> AppResult<()> {
    if p.name.trim().is_empty() {
        return Err(bad("Give the profile a name."));
    }
    if !p.items.iter().any(|i| i.allowed) {
        return Err(bad("Allow at least one quality."));
    }
    if !p.items.iter().any(|i| i.name == p.cutoff || i.qualities.contains(&p.cutoff)) {
        return Err(bad("Pick where upgrades stop."));
    }
    Ok(())
}

async fn create_profile(State(state): State<AppState>, _: Owner, Json(mut p): Json<QualityProfile>) -> AppResult<Json<i64>> {
    check_profile(&p)?;
    p.id = 0;
    Ok(Json(store::save_profile(&state, &p).await.map_err(|_| bad("A profile with that name exists."))?))
}

async fn update_profile(State(state): State<AppState>, _: Owner, Path(id): Path<i64>, Json(mut p): Json<QualityProfile>) -> AppResult<StatusCode> {
    check_profile(&p)?;
    p.id = id;
    store::save_profile(&state, &p).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_profile(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM quality_profiles WHERE id != ?").bind(id).fetch_one(&state.db).await?;
    if left == 0 {
        return Err(bad("Keep at least one profile."));
    }
    sqlx::query("DELETE FROM quality_profiles WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn save_release_profile(state: &AppState, id: Option<i64>, p: &ReleaseProfile) -> AppResult<i64> {
    if p.name.trim().is_empty() {
        return Err(bad("Give it a name."));
    }
    let clean = |v: &[String]| v.iter().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect::<Vec<_>>();
    let (req, ign, tags) = (clean(&p.required), clean(&p.ignored), clean(&p.tags));
    if req.is_empty() && ign.is_empty() {
        return Err(bad("Add a term it must contain or must not contain."));
    }
    let j = |v: &Vec<String>| serde_json::to_string(v).unwrap_or_else(|_| "[]".into());
    Ok(match id {
        Some(id) => {
            sqlx::query("UPDATE release_profiles SET name = ?, enabled = ?, required = ?, ignored = ?, tags = ? WHERE id = ?")
                .bind(p.name.trim())
                .bind(p.enabled)
                .bind(j(&req))
                .bind(j(&ign))
                .bind(j(&tags))
                .bind(id)
                .execute(&state.db)
                .await?;
            id
        }
        None => sqlx::query_scalar("INSERT INTO release_profiles (name, enabled, required, ignored, tags) VALUES (?, ?, ?, ?, ?) RETURNING id")
            .bind(p.name.trim())
            .bind(p.enabled)
            .bind(j(&req))
            .bind(j(&ign))
            .bind(j(&tags))
            .fetch_one(&state.db)
            .await?,
    })
}

async fn create_release_profile(State(state): State<AppState>, _: Owner, Json(p): Json<ReleaseProfile>) -> AppResult<Json<i64>> {
    Ok(Json(save_release_profile(&state, None, &p).await?))
}

async fn update_release_profile(State(state): State<AppState>, _: Owner, Path(id): Path<i64>, Json(p): Json<ReleaseProfile>) -> AppResult<StatusCode> {
    save_release_profile(&state, Some(id), &p).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_release_profile(State(state): State<AppState>, _: Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM release_profiles WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The profile used for a kind of title when none is picked.
pub fn default_profile<'a>(setup: &'a QualitySetup, kind: &str) -> Option<&'a QualityProfile> {
    if kind == "sports"
        && let Some(p) = setup.profiles.iter().find(|p| p.kind == "sports") {
            return Some(p);
        }
    let k = if kind == "movie" { "movie" } else { "series" };
    setup.profiles.iter().find(|p| p.kind == k).or_else(|| setup.profiles.iter().find(|p| p.kind == "any")).or(setup.profiles.first())
}

/// "Try a release": what the engine makes of a title.
async fn try_release(State(state): State<AppState>, _: Owner, Json(t): Json<TryRelease>) -> AppResult<Json<ReleaseDecision>> {
    if t.title.trim().is_empty() {
        return Err(bad("Paste a release name."));
    }
    let setup = store::load(&state).await?;
    let profile = match t.profile_id {
        Some(id) => setup.profiles.iter().find(|p| p.id == id).ok_or(AppError::NotFound)?,
        None => default_profile(&setup, &t.kind).ok_or_else(|| bad("No quality profiles yet."))?,
    };
    let rules = store::rules(&setup);
    let rel = crate::indexers::release::parse(&t.title);
    let c = engine::Candidate {
        title: t.title.trim().to_owned(),
        size: t.size,
        kind: if t.kind == "movie" { "movie".into() } else { "series".into() },
        runtime: t.runtime,
        episodes: (!rel.episodes.is_empty()).then(|| rel.episodes.len() as i64),
        cached: t.cached,
        in_library: t.in_library,
        flags: t.flags.clone(),
        ..Default::default()
    };
    Ok(Json(engine::decide(&rules, profile, &c, None)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Matinee's own "Dolby Vision without HDR10": WEB DV-only releases rank
    /// below their HDR10 copies (even uncached against cached) and above the
    /// next resolution down; DV with HDR10, and Blu-ray DV, are untouched.
    #[test]
    fn dolby_vision_without_hdr10_ranks_lower() {
        let formats: Vec<CustomFormat> = store::any_formats().into_iter().chain(store::matinee_formats()).enumerate().map(|(i, (mut f, _, _))| {
            f.id = i as i64 + 1;
            f
        }).collect();
        let ids: Vec<(String, i64)> = formats.iter().map(|f| (f.name.clone(), f.id)).collect();
        let rules = engine::Rules::new(quality::builtin(), formats, Vec::new());
        let tv = store::any_profile("series", &ids);
        let decide = |title: &str, cached: bool| {
            let c = engine::Candidate { title: title.into(), size: 6_000_000_000, kind: "series".into(), cached, ..Default::default() };
            engine::decide(&rules, &tv, &c, None)
        };
        let dv = |t: &str| decide(t, false).formats.iter().any(|f| f == store::DV_ONLY);
        assert!(dv("Dexter Resurrection S02E06 Panic Attack 2160p ATV WEB-DL DDP5 1 DV H 265-NTb"));
        assert!(dv("Severance.S02E01.2160p.ATVP.WEB-DL.DDP5.1.Atmos.DV.H.265-FLUX"));
        assert!(!dv("Severance.S02E03.2160p.ATVP.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-FLUX"));
        assert!(!dv("Dexter Resurrection S02E05 Out of the Past 2160p ATV WEB-DL DD 5 1 Atmos DoVi HDR H 265-playWEB"));
        assert!(!dv("Show.S01E01.2160p.WEB-DL.DV.HDR10Plus.H.265-GRP"));
        assert!(!dv("Companion 2025 UHD BluRay 1080p DD Atmos 5 1 DoVi HDR10x265-SM737"));
        assert!(!dv("Companion.2025.UHD.BluRay.2160p.TrueHD.Atmos.7.1.DV.HEVC.HYBRID.REMUX-FraMeSToR"));
        assert!(!dv("Some.Show.S01E01.DVDRip.x264-GRP"), "DVDRip is not Dolby Vision");
        let dv_cached = decide("Dexter Resurrection S02E06 Panic Attack 2160p ATV WEB-DL DDP5 1 DV H 265-NTb", true).score;
        let hdr_uncached = decide("Dexter Resurrection S02E06 Panic Attack 2160p AMZN WEB-DL DDP5 1 Atmos DV HDR H 265-FLUX", false).score;
        let hd = decide("Dexter Resurrection S02E06 Panic Attack 1080p AMZN WEB-DL DDP5 1 H 264-FLUX", true).score;
        assert!(hdr_uncached > dv_cached, "{hdr_uncached} > {dv_cached}");
        assert!(dv_cached > hd, "{dv_cached} > {hd}");
    }

    /// Matinee's engine against what live Sonarr and Radarr decided for the
    /// same 309 releases (tests/fixtures/arr_decisions.json).
    #[test]
    fn matches_sonarr_and_radarr() {
        let fixtures: Vec<Value> = serde_json::from_str(include_str!("../../tests/fixtures/arr_decisions.json")).unwrap();
        let formats: Vec<CustomFormat> = store::any_formats().into_iter().enumerate().map(|(i, (mut f, _, _))| {
            f.id = i as i64 + 1;
            f
        }).collect();
        let ids: Vec<(String, i64)> = formats.iter().map(|f| (f.name.clone(), f.id)).collect();
        let rules = engine::Rules::new(quality::builtin(), formats, Vec::new());
        let (tv, movie) = (store::any_profile("series", &ids), store::any_profile("movie", &ids));
        let (mut quality_ok, mut score_ok, mut total) = (0, 0, 0);
        let mut misses = Vec::new();
        for f in &fixtures {
            let app = f["app"].as_str().unwrap();
            let title = f["title"].as_str().unwrap();
            let want_q = quality::from_app_name(f["quality"].as_str().unwrap());
            let want_score = f["score"].as_i64().unwrap();
            let cached = f["formats"].as_array().unwrap().iter().any(|x| x == "Cached on Premiumize");
            let c = engine::Candidate { title: title.into(), size: f["size"].as_u64().unwrap_or(0), kind: if app == "radarr" { "movie".into() } else { "series".into() }, cached, ..Default::default() };
            // The apps don't score releases they couldn't match to the title.
            let unmatched = f["rejections"].as_array().unwrap().iter().any(|r| {
                let r = r.as_str().unwrap_or_default();
                r.starts_with("Unknown Series") || r.starts_with("Unknown Movie") || r.starts_with("Unable to") || r.starts_with("Wrong season") || r.contains("wasn't requested")
            });
            if unmatched {
                continue;
            }
            let d = engine::decide(&rules, if app == "radarr" { &movie } else { &tv }, &c, None);
            total += 1;
            if d.quality == want_q {
                quality_ok += 1;
            }
            if d.score == want_score {
                score_ok += 1;
            }
            if d.quality != want_q || d.score != want_score {
                misses.push(format!("{app}: {title}\n    quality {} want {want_q}, score {} want {want_score} (formats {:?} want {:?})", d.quality, d.score, d.formats, f["formats"]));
            }
        }
        println!("quality {quality_ok}/{total}, score {score_ok}/{total}");
        for m in &misses {
            println!("{m}");
        }
        // Every release the apps matched to its title must come out the same.
        assert_eq!(quality_ok, total, "quality agreement {quality_ok}/{total}");
        assert_eq!(score_ok, total, "score agreement {score_ok}/{total}");
    }
}

#[derive(Deserialize)]
struct WantedQuery {
    /// missing or upgrade (empty: both)
    #[serde(default)]
    reason: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    limit: Option<usize>,
}

/// Sonarr's and Radarr's Wanted pages: missing, and below the cutoff.
async fn wanted(State(state): State<AppState>, _: Owner, q: Query<WantedQuery>) -> AppResult<Json<WantedReply>> {
    let cat = catalog::load(&state).await?;
    let searched: std::collections::HashMap<String, String> = sqlx::query_as("SELECT target, last_search FROM acquire_searched").fetch_all(&state.db).await?.into_iter().collect();
    let all = cat.wanted_list(true);
    let missing = all.iter().filter(|w| w.2 == catalog::Want::Missing).count() as i64;
    let upgrades = all.len() as i64 - missing;
    let mut items: Vec<WantedItem> = all
        .into_iter()
        .filter(|(t, _, w)| {
            (q.kind.is_empty() || t.kind == q.kind)
                && match q.reason.as_str() {
                    "missing" => *w == catalog::Want::Missing,
                    "upgrade" => *w != catalog::Want::Missing,
                    _ => true,
                }
        })
        .map(|(t, e, w)| WantedItem {
            title_id: t.id,
            episode_id: e.map(|e| e.id),
            kind: t.kind.clone(),
            title: t.title.clone(),
            year: t.year,
            poster: t.poster.clone(),
            season: e.map(|e| e.season),
            number: e.map(|e| e.number),
            episode_title: e.map(|e| e.name.clone()).unwrap_or_default(),
            air_date: e.and_then(|e| e.air_date.clone()),
            reason: if w == catalog::Want::Missing { "missing".into() } else { "upgrade".into() },
            file_quality: match w {
                catalog::Want::Upgrade(d) => Some(d.quality),
                catalog::Want::Missing => None,
            },
            last_search: searched.get(&match e { Some(e) => format!("e:{}", e.id), None => format!("t:{}", t.id) }).cloned(),
            not_out_yet: e.is_none() && !t.available,
        })
        .collect();
    items.sort_by(|a, b| b.air_date.cmp(&a.air_date).then(a.title.cmp(&b.title)));
    items.truncate(q.limit.unwrap_or(300).min(2000));
    Ok(Json(WantedReply { items, missing, upgrades }))
}

#[derive(Deserialize)]
struct ShadowQuery {
    #[serde(default)]
    verdict: String,
    #[serde(default)]
    limit: Option<i64>,
}

pub(crate) fn what_of(eps: &[(i64, i64)]) -> String {
    match eps {
        [] => String::new(),
        [(s, e)] => format!("S{s:02}E{e:02}"),
        many if many.len() > 3 => {
            let (first, last) = (many[0].0, many[many.len() - 1].0);
            if first == last { format!("S{first:02} (pack)") } else { format!("S{first:02}–S{last:02} (pack)") }
        }
        many => many.iter().map(|(s, e)| format!("S{s:02}E{e:02}")).collect::<Vec<_>>().join(" "),
    }
}

/// Matinee's picks next to what the apps grabbed (and grabs Matinee had no pick for).
async fn shadow(State(state): State<AppState>, _: Owner, q: Query<ShadowQuery>) -> AppResult<Json<Vec<ShadowDecision>>> {
    use sqlx::Row;
    let limit = q.limit.unwrap_or(200).clamp(1, 1000);
    let mut out = Vec::new();
    let eps_of = |json: &str| -> Vec<i64> { serde_json::from_str(json).unwrap_or_default() };
    let numbers = |ids: Vec<i64>, state: AppState| async move {
        let mut v = Vec::new();
        for id in ids {
            if let Ok(Some(r)) = sqlx::query_as::<_, (i64, i64)>("SELECT season, number FROM episodes WHERE id = ?").bind(id).fetch_optional(&state.db).await {
                v.push(r);
            }
        }
        v.sort();
        v
    };
    if q.verdict != "arr_only" {
        let filter = if q.verdict.is_empty() { String::new() } else { format!("WHERE d.verdict = '{}'", q.verdict.replace('\'', "")) };
        let rows = sqlx::query(&format!("SELECT d.*, t.title, t.poster FROM acquire_decisions d JOIN titles t ON t.id = d.title_id {filter} ORDER BY d.at DESC LIMIT {limit}")).fetch_all(&state.db).await?;
        for r in rows {
            let nums = numbers(eps_of(&r.get::<String, _>("episode_ids")), state.clone()).await;
            out.push(ShadowDecision {
                id: r.get("id"),
                at: r.get("at"),
                title_id: r.get("title_id"),
                title: r.get("title"),
                poster: r.get("poster"),
                what: what_of(&nums),
                via: r.get("via"),
                action: r.get("action"),
                reason: r.get("reason"),
                release_title: r.get("release_title"),
                indexer: r.get("indexer"),
                quality: r.get("quality"),
                score: r.get("score"),
                cached: r.get("cached"),
                size: r.get::<i64, _>("size") as u64,
                candidates: r.get("candidates"),
                arr_title: r.get("arr_title"),
                arr_quality: r.get("arr_quality"),
                arr_score: r.get("arr_score"),
                arr_at: r.get("arr_at"),
                verdict: r.get("verdict"),
                message: r.get("message"),
            });
        }
    }
    if q.verdict.is_empty() || q.verdict == "arr_only" {
        let rows = sqlx::query(&format!("SELECT g.*, t.title, t.poster FROM arr_grabs g JOIN titles t ON t.id = g.title_id WHERE g.decision_id IS NULL ORDER BY g.at DESC LIMIT {limit}")).fetch_all(&state.db).await?;
        for r in rows {
            let nums = numbers(eps_of(&r.get::<String, _>("episode_ids")), state.clone()).await;
            out.push(ShadowDecision {
                id: -r.get::<i64, _>("id"),
                at: r.get("at"),
                title_id: r.get("title_id"),
                title: r.get("title"),
                poster: r.get("poster"),
                what: what_of(&nums),
                via: r.get("app"),
                arr_title: Some(r.get("release_title")),
                arr_quality: Some(r.get("quality")),
                arr_score: r.get("score"),
                arr_at: Some(r.get("at")),
                verdict: "arr_only".into(),
                ..Default::default()
            });
        }
        out.sort_by(|a, b| b.at.cmp(&a.at));
        out.truncate(limit as usize);
    }
    Ok(Json(out))
}

async fn summary(State(state): State<AppState>, _: Owner) -> AppResult<Json<ShadowSummary>> {
    let since = (chrono::Utc::now() - chrono::TimeDelta::days(14)).to_rfc3339();
    let verdicts: Vec<(String, i64)> = sqlx::query_as("SELECT verdict, COUNT(*) FROM acquire_decisions WHERE at > ? GROUP BY verdict ORDER BY 2 DESC").bind(&since).fetch_all(&state.db).await?;
    let arr_only: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM arr_grabs WHERE decision_id IS NULL AND at > ?").bind(&since).fetch_one(&state.db).await?;
    let modes = ["series", "movie", "sports"].iter().map(|k| ((*k).to_owned(), sync::mode(&state, k))).collect();
    Ok(Json(ShadowSummary { verdicts, arr_only, modes, last_rss: sync::LAST_RSS.lock().unwrap().clone() }))
}

/// Runs the RSS check, the search or the comparison now.
async fn run_now(State(state): State<AppState>, _: Owner, Path(job): Path<String>) -> AppResult<Json<String>> {
    let r = match job.as_str() {
        "rss" => sync::rss(&state).await,
        "search" => sync::search(&state).await,
        "compare" => sync::compare(&state).await,
        _ => return Err(AppError::NotFound),
    };
    r.map(Json).map_err(|e| bad(format!("{e:#}")))
}

/// Would Matinee's naming give every file in the library the name it has now?
/// (Read-only: it only compares names.)
pub async fn naming_check_report(state: &AppState) -> anyhow::Result<NamingCheck> {
    use sqlx::Row;
    let n = naming::Naming::from_settings(state);
    let files = sqlx::query(
        "SELECT f.path, f.quality, f.release_group, f.part_number, f.episode_id, t.id AS tid, t.kind, t.title, t.year, t.path AS tpath, t.series_type
         FROM media_files f JOIN titles t ON t.id = f.title_id WHERE f.present = 1 AND t.kind IN ('series', 'movie', 'sports') AND t.path IS NOT NULL",
    )
    .fetch_all(&state.db)
    .await?;
    let mut out = NamingCheck::default();
    for f in files {
        let path: String = f.get("path");
        let (dir, file) = path.rsplit_once('/').unwrap_or(("", &path));
        let stem = file.rsplit_once('.').map(|(a, _)| a).unwrap_or(file);
        let (proper, repack) = (stem.ends_with(" Proper"), stem.ends_with(" REPACK"));
        let kind: String = f.get("kind");
        let quality = quality::from_app_name(&f.get::<String, _>("quality"));
        let qf = naming::quality_full(&quality, &kind, proper, repack);
        let tpath: String = f.get("tpath");
        let (title, year): (String, Option<i64>) = (f.get("title"), f.get("year"));
        let expected = if kind == "sports" {
            let Some(eid) = f.get::<Option<i64>, _>("episode_id") else { continue };
            let Some((season, number, name, event_id)) = sqlx::query_as::<_, (i64, i64, String, Option<String>)>("SELECT season, number, name, event_id FROM episodes WHERE id = ?").bind(eid).fetch_optional(&state.db).await? else { continue };
            let sn = sports::SportsNaming::from_settings(state);
            let e = sports::EventName { league: &title, season, episode: number, part_number: f.get("part_number"), event_title: &name, quality_full: qf, event_id: event_id.as_deref() };
            format!("{tpath}/{}/{}", sports::season_folder(&sn, season), sports::event_file(&sn, &e))
        } else if kind == "movie" {
            let m = naming::MovieName { title: &title, year, quality_full: qf, release_group: "", imdb: None, tmdb: None, edition: "" };
            let root = tpath.rsplit_once('/').map(|(r, _)| r).unwrap_or("");
            format!("{root}/{}/{}", naming::movie_folder(&n, &m), naming::movie_file(&n, &m))
        } else {
            let eps: Vec<(i64, i64, String, Option<String>, Option<i64>)> = sqlx::query_as("SELECT season, number, name, air_date, absolute FROM episodes WHERE file_path = ? ORDER BY season, number")
                .bind(&path)
                .fetch_all(&state.db)
                .await?;
            if eps.is_empty() {
                continue;
            }
            let root = tpath.rsplit_once('/').map(|(r, _)| r).unwrap_or("");
            let e = naming::EpisodeName {
                series_title: &title,
                series_year: year,
                series_type: &f.get::<String, _>("series_type"),
                episodes: eps.iter().map(|(s, n, t, a, abs)| (*s, *n, t.as_str(), a.as_deref(), *abs)).collect(),
                quality_full: qf,
                release_group: "",
            };
            format!("{root}/{}/{}/{}", naming::series_folder(&n, &title, year), naming::season_folder(&n, eps[0].0), naming::episode_file(&n, &e))
        };
        out.total += 1;
        let actual = format!("{dir}/{stem}");
        if actual == expected {
            out.same += 1;
        } else if out.differences.len() < 100 {
            out.differences.push((actual, expected));
        }
    }
    Ok(out)
}

async fn naming_check(State(state): State<AppState>, _: Owner) -> AppResult<Json<NamingCheck>> {
    Ok(Json(naming_check_report(&state).await?))
}
