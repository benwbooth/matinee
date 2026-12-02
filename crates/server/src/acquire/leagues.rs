//! Matinee looking after sports leagues itself (after the Sportarr cutover),
//! the way Sportarr does: events come from sportarr.net (TheSportsDB-style
//! data, no key, same event ids as Sportarr's file names), a new event takes
//! the next episode number of its season, and it's monitored when the league
//! is and its event type is one the league follows.

use super::{movies, sports};
use crate::library::import::Arr;
use crate::AppState;
use chrono::{Datelike, Utc};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

fn base(state: &AppState) -> String {
    state.settings.text("metadata.sports_url").trim_end_matches('/').to_owned()
}

async fn get(state: &AppState, path: &str) -> anyhow::Result<Value> {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).user_agent(concat!("Matinee/", env!("CARGO_PKG_VERSION"))).build()?;
    let res = http.get(format!("{}/api/v2/json/{path}", base(state))).send().await.map_err(|e| anyhow::anyhow!("can't reach the sports service ({})", e.without_url()))?;
    Ok(res.error_for_status()?.json().await?)
}

/// A league's events in one season (TheSportsDB v2 shape).
pub async fn season_events(state: &AppState, league: &str, season: i64) -> anyhow::Result<Vec<Value>> {
    let v = get(state, &format!("schedule/league/{league}/{season}")).await?;
    Ok(v.pointer("/data/schedule").and_then(Value::as_array).cloned().unwrap_or_default())
}

/// Sportarr's event-type names ("PPV,FightNight") for Matinee's.
fn type_name(t: &str) -> &'static str {
    match t {
        "ppv" => "PPV",
        "fightnight" => "FightNight",
        "dwcs" => "ContenderSeries",
        _ => "Other",
    }
}

#[derive(Default, Debug, PartialEq)]
pub struct LeagueSync {
    pub added: usize,
    pub updated: usize,
}

/// Brings a league's events for these seasons in line with sportarr.net:
/// renamed or moved events are updated (by event id), new ones added.
/// Events are never removed here (Sportarr keeps them too).
pub async fn sync_events(state: &AppState, title_id: i64, events: &[Value]) -> anyhow::Result<LeagueSync> {
    let (monitored, parts, types): (bool, Option<String>, Option<String>) = sqlx::query_as("SELECT monitored, monitored_parts, event_types FROM titles WHERE id = ?").bind(title_id).fetch_one(&state.db).await?;
    let follows: Vec<String> = types.unwrap_or_default().split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    let today = Utc::now().format("%Y-%m-%d").to_string();
    let existing: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>("SELECT event_id, id FROM episodes WHERE title_id = ? AND event_id IS NOT NULL").bind(title_id).fetch_all(&state.db).await?.into_iter().collect();
    let s = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).map(str::to_owned).filter(|x| !x.is_empty());
    let mut fresh: Vec<&Value> = Vec::new();
    let mut out = LeagueSync::default();
    for e in events {
        let Some(id) = s(e, "idEvent") else { continue };
        let Some(row) = existing.get(&id) else {
            fresh.push(e);
            continue;
        };
        let title = s(e, "strEvent").unwrap_or_default();
        sqlx::query("UPDATE episodes SET name = ?, air_date = COALESCE(?, air_date), air_date_utc = COALESCE(?, air_date_utc), overview = COALESCE(?, overview), event_type = ? WHERE id = ?")
            .bind(&title)
            .bind(s(e, "dateEvent"))
            .bind(s(e, "strTimestamp"))
            .bind(s(e, "strDescriptionEN"))
            .bind(sports::event_type(&title))
            .bind(row)
            .execute(&state.db)
            .await?;
        out.updated += 1;
    }
    // New events: in date order, each the next number of its season.
    fresh.sort_by_key(|e| s(e, "strTimestamp").or(s(e, "dateEvent")).unwrap_or_default());
    for e in fresh {
        let id = s(e, "idEvent").unwrap_or_default();
        let title = s(e, "strEvent").unwrap_or_default();
        let date = s(e, "dateEvent");
        let season: i64 = s(e, "strSeason").and_then(|x| x.get(..4).and_then(|y| y.parse().ok())).or_else(|| date.as_deref().and_then(|d| d.get(..4)?.parse().ok())).unwrap_or_else(|| Utc::now().year() as i64);
        let number: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(number), 0) + 1 FROM episodes WHERE title_id = ? AND season = ?").bind(title_id).bind(season).fetch_one(&state.db).await?;
        let kind = sports::event_type(&title);
        // Sportarr's "Future" monitoring: upcoming events of the followed types.
        let watch = monitored && follows.iter().any(|f| f == &type_name(kind).to_lowercase()) && date.as_deref().is_none_or(|d| d >= today.as_str());
        let source_id: i64 = id.trim_start_matches("ev-").parse().unwrap_or_else(|_| -(2_000_000_000 + season * 1000 + number));
        sqlx::query(
            "INSERT INTO episodes (title_id, season, number, name, overview, air_date, air_date_utc, runtime, monitored, source_id, event_id, event_type, monitored_parts)
             VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?) ON CONFLICT (title_id, source_id) DO NOTHING",
        )
        .bind(title_id)
        .bind(season)
        .bind(number)
        .bind(&title)
        .bind(s(e, "strDescriptionEN").unwrap_or_default())
        .bind(&date)
        .bind(s(e, "strTimestamp"))
        .bind(watch)
        .bind(source_id)
        .bind(&id)
        .bind(kind)
        .bind(&parts)
        .execute(&state.db)
        .await?;
        out.added += 1;
    }
    Ok(out)
}

/// Last season, this one and next, for one league.
pub async fn refresh_one(state: &AppState, title_id: i64, league: &str) -> anyhow::Result<LeagueSync> {
    let year = Utc::now().year() as i64;
    let mut total = LeagueSync::default();
    for season in [year - 1, year, year + 1] {
        let events = season_events(state, league, season).await?;
        let s = sync_events(state, title_id, &events).await?;
        total.added += s.added;
        total.updated += s.updated;
    }
    sqlx::query("UPDATE titles SET updated_at = ? WHERE id = ?").bind(Utc::now().to_rfc3339()).bind(title_id).execute(&state.db).await?;
    Ok(total)
}

/// Every league Matinee looks after (part of the twice-daily refresh).
pub async fn refresh(state: &AppState) -> anyhow::Result<String> {
    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT t.id, x.value FROM titles t JOIN external_ids x ON x.title_id = t.id AND x.kind = 'sportarrnet' WHERE t.kind = 'sports' AND t.source = 'matinee'").fetch_all(&state.db).await?;
    let (mut ok, mut added, mut failed) = (0, 0, 0);
    for (id, league) in rows {
        match refresh_one(state, id, &league).await {
            Ok(s) => {
                ok += 1;
                added += s.added;
            }
            Err(_) => failed += 1,
        }
    }
    Ok(format!("{ok} leagues refreshed, {added} new events{}", if failed > 0 { format!(", {failed} failed") } else { String::new() }))
}

/// Takes over from Sportarr: its leagues become Matinee's own (events keyed
/// by sportarr.net's event id), its blocklist and history come across, and
/// Matinee starts downloading sports itself. Refuses while Sportarr still has
/// something downloading.
pub async fn takeover_sportarr(state: &AppState) -> anyhow::Result<String> {
    let arr = Arr::new(state, "sportarr")?.ok_or_else(|| anyhow::anyhow!("Sportarr isn't set up in Matinee (or was already taken over)"))?;
    let queue = arr.get("queue?pageSize=100").await?;
    let waiting = queue.get("totalRecords").and_then(Value::as_i64).unwrap_or(0);
    if waiting > 0 {
        anyhow::bail!("Sportarr still has {waiting} in its queue; try again once it's empty");
    }
    // One last import (with Sportarr's event ids, types and parts).
    crate::library::import::run(state).await.ok();
    let (_, history) = movies::take_extras(state, &arr, "sportarr").await?;
    let leagues = arr.get_raw("api/leagues").await?;
    let titles: Vec<(i64, i64)> = sqlx::query_as("SELECT id, source_id FROM titles WHERE source = 'sportarr'").fetch_all(&state.db).await?;
    // Sportarr's own blocklist (its Sonarr-style API has none).
    let mut blocked = 0;
    let bl = arr.get_raw("api/blocklist?pageSize=1000").await.unwrap_or(Value::Null);
    for r in bl.get("blocklist").and_then(Value::as_array).into_iter().flatten() {
        let Some(title) = r.get("title").and_then(Value::as_str) else { continue };
        let ep: Option<(i64, i64)> = match r.get("eventId").and_then(Value::as_i64) {
            Some(e) => sqlx::query_as("SELECT x.id, x.title_id FROM episodes x JOIN titles t ON t.id = x.title_id WHERE t.source = 'sportarr' AND x.source_id = ?").bind(e).fetch_optional(&state.db).await?,
            None => None,
        };
        sqlx::query("INSERT INTO release_blocklist (title_id, episode_ids, release_title, norm, reason, at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(ep.map(|e| e.1))
            .bind(ep.map(|e| json!([e.0]).to_string()))
            .bind(title)
            .bind(crate::indexers::release::normalize(title))
            .bind(format!("From Sportarr's blocklist{}", r.get("message").and_then(Value::as_str).map(|m| format!(": {m}")).unwrap_or_default()))
            .bind(r.get("blockedAt").and_then(Value::as_str).unwrap_or_default())
            .execute(&state.db)
            .await?;
        blocked += 1;
    }
    let mut converted = Vec::new();
    for (id, lid) in &titles {
        let l = leagues.as_array().into_iter().flatten().find(|l| l.get("id").and_then(Value::as_i64) == Some(*lid));
        let Some(ext) = l.and_then(|l| l.get("externalId")).and_then(Value::as_str) else { continue };
        sqlx::query("INSERT OR IGNORE INTO external_ids (title_id, kind, value) VALUES (?, 'sportarrnet', ?)").bind(id).bind(ext).execute(&state.db).await?;
        // Sportarr's event ids step aside (negative); events are found by
        // their sportarr.net id from now on.
        sqlx::query("UPDATE episodes SET source_id = -source_id WHERE title_id = ? AND source_id > 0").bind(id).execute(&state.db).await?;
        let new_id: i64 = ext.trim_start_matches("lg-").parse().unwrap_or(-id);
        sqlx::query("UPDATE titles SET source = 'matinee', source_id = ? WHERE id = ?").bind(new_id).bind(id).execute(&state.db).await?;
        converted.push((*id, ext.to_owned()));
    }
    let mut set = matinee_core::SettingsUpdate::new();
    set.insert("acquire.sports_mode".into(), json!("matinee"));
    set.insert("library.sportarr_url".into(), json!(""));
    state.settings.update(&state.db, set, None).await.map_err(|e| anyhow::anyhow!(e))?;
    let mut added = 0;
    let mut problems = Vec::new();
    for (id, ext) in &converted {
        match refresh_one(state, *id, ext).await {
            Ok(s) => added += s.added,
            Err(e) => problems.push(format!("{ext}: {e:#}")),
        }
    }
    state
        .events
        .emit(crate::events::EventInput::new("acquire.takeover", matinee_core::Level::Info, "acquire", format!("Matinee took over sports from Sportarr: {} leagues, {blocked} blocklisted releases, {history} history entries", converted.len())))
        .await;
    let mut msg = format!(
        "Took over {} leagues ({added} new events from sportarr.net), {blocked} blocklisted releases and {history} history entries from Sportarr. Matinee now downloads sports itself; Sportarr can be switched off.",
        converted.len()
    );
    if !problems.is_empty() {
        msg.push_str(&format!(" Couldn't refresh yet (the twice-daily refresh tries again): {}", problems.join("; ")));
    }
    Ok(msg)
}
