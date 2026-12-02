//! Sports, the way Sportarr handles them: a league is a title, its events are
//! episodes (season = year), and fighting events come in card parts (Early
//! Prelims, Prelims, Main Card) that are separate releases and separate files
//! ("UFC - S2026E26 - pt3 - UFC 329 … - WEBDL-1080p - {sportarr-ev-1662647}").

use super::naming;
use crate::indexers::release;
use crate::library::import::Arr;
use crate::AppState;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}

re!(PPV, r"(?i)^ufc\s+(\d{2,4})\b");
re!(FIGHT_NIGHT, r"(?i)\bufc\s+fight\s+night\s+(\d{1,4})\b|\bufc\s+fn\s+(\d{1,4})\b");
re!(ON_NETWORK, r"(?i)\bufc\s+on\s+(espn|abc|fox|fx|paramount)\+?\s+(\d{1,4})\b");
re!(DWCS, r"(?i)\b(?:dana\s+whites?\s+contender\s+series|dwcs)\b");
re!(WEEK, r"(?i)\b(?:week|w)\s*(\d{1,2})\b|\bS\d{1,2}E(\d{1,2})\b");
re!(DATE, r"\b((?:19|20)\d{2})[.\- _](\d{2})[.\- _](\d{2})\b");
re!(EARLY, r"(?i)\bearly[\s._-]*prelims?\b");
re!(PRELIMS, r"(?i)\bprelims?\b|\bpreliminary\b");
re!(MAIN, r"(?i)\bmain[\s._-]*(?:card|event)\b|\bmain[\s._-]*show\b");
re!(POST, r"(?i)\bpost[\s._-]*(?:show|fight)\b");
re!(SPORTARR_ID, r"\{?sportarr-(ev-\d+)\}?");

/// ppv, fightnight, dwcs or other, from the event's title.
pub fn event_type(title: &str) -> &'static str {
    // (ESPN names Fight Nights without their number.)
    if FIGHT_NIGHT.is_match(title) || ON_NETWORK.is_match(title) || title.to_lowercase().contains("fight night") {
        "fightnight"
    } else if PPV.is_match(title) {
        "ppv"
    } else if DWCS.is_match(title) {
        "dwcs"
    } else {
        "other"
    }
}

/// The card parts an event has, in order (part numbers count from 1).
pub fn parts_of(event_type: &str) -> &'static [&'static str] {
    match event_type {
        "ppv" => &["Early Prelims", "Prelims", "Main Card"],
        "fightnight" => &["Prelims", "Main Card"],
        _ => &[],
    }
}

pub fn part_number(event_type: &str, part: &str) -> Option<i64> {
    parts_of(event_type).iter().position(|p| p.eq_ignore_ascii_case(part)).map(|i| i as i64 + 1)
}

/// Which card part a release is ("" = the whole event).
pub fn part_of_release(title: &str) -> &'static str {
    let t = title.replace(['.', '_'], " ");
    if EARLY.is_match(&t) {
        "Early Prelims"
    } else if PRELIMS.is_match(&t) {
        "Prelims"
    } else if MAIN.is_match(&t) {
        "Main Card"
    } else if POST.is_match(&t) {
        "Post Show"
    } else {
        ""
    }
}

/// The event's own key in a title: ("ppv", 329), ("fightnight", 285), ("espn", 70).
fn event_key(title: &str) -> Option<(String, i64)> {
    let t = title.replace(['.', '_'], " ");
    if let Some(c) = FIGHT_NIGHT.captures(&t) {
        return c.get(1).or(c.get(2)).and_then(|m| m.as_str().parse().ok()).map(|n| ("fightnight".to_owned(), n));
    }
    if let Some(c) = ON_NETWORK.captures(&t) {
        return c[2].parse().ok().map(|n| (c[1].to_lowercase(), n));
    }
    if let Some(c) = PPV.captures(t.trim()) {
        return c[1].parse().ok().filter(|n| *n < 1900 || *n > 2100).map(|n| ("ppv".to_owned(), n));
    }
    None
}

/// Fighters' names without accents ("Procházka" is "Prochazka" in releases).
fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' => 'a',
            'ç' | 'č' | 'ć' => 'c',
            'é' | 'è' | 'ê' | 'ë' | 'ě' | 'ē' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ñ' | 'ń' | 'ň' => 'n',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'ů' => 'u',
            'ý' | 'ÿ' => 'y',
            'š' | 'ś' => 's',
            'ž' | 'ź' | 'ż' => 'z',
            'ř' => 'r',
            'ł' => 'l',
            'đ' | 'ď' => 'd',
            'ť' => 't',
            'ğ' => 'g',
            other => other,
        })
        .collect()
}

/// A league's event, as the matcher sees it.
pub struct Event<'a> {
    pub id: i64,
    pub title: &'a str,
    pub date: Option<&'a str>,
}

/// Which event a release is for: by number (UFC 329, Fight Night 285, on ESPN
/// 70), then by date, then by the fighters' names ("McGregor vs Holloway").
pub fn match_event<'a>(release_title: &str, league: &str, events: &'a [Event<'a>]) -> Option<&'a Event<'a>> {
    let t = release_title.replace(['.', '_'], " ");
    let norm = release::normalize(&t);
    if !norm.starts_with(&release::normalize(league)) && !DWCS.is_match(&t) {
        return None;
    }
    let key = event_key(&t);
    if let Some(key) = &key
        && let Some(e) = events.iter().find(|e| event_key(e.title).as_ref() == Some(key)) {
            return Some(e);
        }
    // A numbered release can still be an event named without its number (from
    // ESPN): only those are tried by date and fighters below.
    let unnumbered: Vec<&Event> = events.iter().filter(|e| key.is_none() || event_key(e.title).is_none()).collect();
    let events = unnumbered;
    if DWCS.is_match(&t) {
        // "Dana Whites Contender Series S10E06" / "Week 6" (+ the year).
        let week = WEEK.captures(&t).and_then(|c| c.get(1).or(c.get(2))).and_then(|m| m.as_str().parse::<i64>().ok());
        let year = DATE.captures(&t).map(|c| c[1].to_owned()).or_else(|| Regex::new(r"\b(20\d{2})\b").unwrap().captures(&t).map(|c| c[1].to_owned()));
        return events.iter().copied().filter(|e| DWCS.is_match(e.title)).find(|e| {
            let ew = WEEK.captures(e.title).and_then(|c| c.get(1).or(c.get(2))).and_then(|m| m.as_str().parse::<i64>().ok());
            ew.is_some() && ew == week && year.as_ref().is_none_or(|y| e.date.is_some_and(|d| d.starts_with(y.as_str())))
        });
    }
    if let Some(c) = DATE.captures(&t) {
        let date = format!("{}-{}-{}", &c[1], &c[2], &c[3]);
        if let Some(e) = events.iter().copied().find(|e| e.date.is_some_and(|d| d.starts_with(&date))) {
            return Some(e);
        }
    }
    // The headliners: "X vs Y" in both.
    let vs = Regex::new(r"(?i)([a-z]+)\s+vs?\s+([a-z]+)").unwrap();
    let pair = vs.captures(&fold(&norm)).map(|c| (c[1].to_owned(), c[2].to_owned()))?;
    events.iter().copied().find(|e| vs.captures(&fold(&release::normalize(e.title))).is_some_and(|c| c[1] == pair.0 && c[2] == pair.1))
}

/// Search words for an event: "UFC 329" / "UFC Fight Night 285", or the title.
pub fn search_terms(event_title: &str) -> Vec<String> {
    let t = event_title.replace(['.', '_'], " ");
    let mut out = Vec::new();
    match event_key(&t) {
        Some((k, n)) if k == "ppv" => out.push(format!("UFC {n}")),
        Some((k, n)) if k == "fightnight" => out.push(format!("UFC Fight Night {n}")),
        Some((k, n)) => out.push(format!("UFC on {} {n}", k.to_uppercase())),
        None => {}
    }
    let words = crate::indexers::search_words(event_title);
    if !out.contains(&words) {
        out.push(words);
    }
    out
}

/// Sportarr's event id written in a file name ("{sportarr-ev-1662647}").
pub fn sportarr_id_in(name: &str) -> Option<String> {
    SPORTARR_ID.captures(name).map(|c| c[1].to_owned())
}

/// Sportarr's naming settings.
pub struct SportsNaming {
    pub league_folder: String,
    pub season_folder: String,
    pub file: String,
}

impl SportsNaming {
    pub fn from_settings(state: &AppState) -> SportsNaming {
        SportsNaming { league_folder: state.settings.text("naming.sports_league_folder"), season_folder: state.settings.text("naming.sports_season_folder"), file: state.settings.text("naming.sports_file") }
    }
}

pub struct EventName<'a> {
    pub league: &'a str,
    pub season: i64,
    pub episode: i64,
    pub part_number: Option<i64>,
    pub event_title: &'a str,
    pub quality_full: String,
    pub event_id: Option<&'a str>,
}

/// "UFC - S2026E26 - pt3 - UFC 329 McGregor vs Holloway 2 - WEBDL-1080p - {sportarr-ev-1662647}"
pub fn event_file(n: &SportsNaming, e: &EventName) -> String {
    let token = Regex::new(r"\{([^{}]+)\}").unwrap();
    let out = token.replace_all(&n.file, |c: &regex::Captures| match c[1].trim() {
        "Series" | "League" => naming::clean(e.league),
        "Season" => format!("S{}", e.season),
        "Episode" => format!("E{:02}", e.episode),
        "Part" => e.part_number.map(|p| format!(" - pt{p}")).unwrap_or_default(),
        "Event Title" => naming::clean(e.event_title),
        "Quality Full" => e.quality_full.clone(),
        "Sportarr Id" => e.event_id.map(|i| format!("{{sportarr-{i}}}")).unwrap_or_default(),
        _ => String::new(),
    });
    let out = Regex::new(r"\s{2,}").unwrap().replace_all(&out, " ");
    out.trim().trim_end_matches([' ', '-']).trim().to_owned()
}

pub fn season_folder(n: &SportsNaming, season: i64) -> String {
    n.season_folder.replace("{Season}", &season.to_string())
}

/// Reads Sportarr's own event and file data (event ids, card parts, part
/// files) onto the league and events imported through its Sonarr-style API.
pub async fn enrich_from_sportarr(state: &AppState) -> anyhow::Result<usize> {
    let Some(arr) = Arr::new(state, "sportarr")? else { return Ok(0) };
    let leagues = arr.get_raw("api/leagues").await?;
    let mut n = 0;
    for l in leagues.as_array().into_iter().flatten() {
        let lid = l.get("id").and_then(Value::as_i64).unwrap_or(0);
        let title_id: Option<i64> = sqlx::query_scalar("SELECT id FROM titles WHERE source = 'sportarr' AND source_id = ?").bind(lid).fetch_optional(&state.db).await?;
        let Some(title_id) = title_id else { continue };
        sqlx::query("UPDATE titles SET monitored_parts = ?, event_types = ? WHERE id = ?")
            .bind(l.get("monitoredParts").and_then(Value::as_str).unwrap_or_default())
            .bind(l.get("monitoredEventTypes").and_then(Value::as_str).unwrap_or_default())
            .bind(title_id)
            .execute(&state.db)
            .await?;
        let events = arr.get_raw(&format!("api/events?leagueId={lid}")).await?;
        for e in events.as_array().into_iter().flatten() {
            let eid = e.get("id").and_then(Value::as_i64).unwrap_or(0);
            let title = e.get("title").and_then(Value::as_str).unwrap_or_default();
            let ep: Option<i64> = sqlx::query_scalar("SELECT id FROM episodes WHERE title_id = ? AND source_id = ?").bind(title_id).bind(eid).fetch_optional(&state.db).await?;
            let Some(ep) = ep else { continue };
            sqlx::query("UPDATE episodes SET event_id = ?, event_type = ?, monitored_parts = ? WHERE id = ?")
                .bind(e.get("externalId").and_then(Value::as_str))
                .bind(event_type(title))
                .bind(e.get("monitoredParts").and_then(Value::as_str))
                .bind(ep)
                .execute(&state.db)
                .await?;
            for f in e.get("files").and_then(Value::as_array).into_iter().flatten() {
                let path = crate::library::import::map_path(state, f.get("filePath").and_then(Value::as_str).unwrap_or_default());
                sqlx::query("UPDATE media_files SET episode_id = ?, title_id = ?, part = ?, part_number = ? WHERE path = ?")
                    .bind(ep)
                    .bind(title_id)
                    .bind(f.get("partName").and_then(Value::as_str))
                    .bind(f.get("partNumber").and_then(Value::as_i64))
                    .bind(&path)
                    .execute(&state.db)
                    .await?;
            }
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ufc_events_and_parts() {
        let events = [
            Event { id: 1, title: "UFC 329 McGregor vs Holloway 2", date: Some("2026-07-11") },
            Event { id: 2, title: "UFC Fight Night 285 Hernandez vs Rodrigues", date: Some("2026-08-22") },
            Event { id: 3, title: "Dana Whites Contender Series season 10 Week 6", date: Some("2026-09-16") },
            Event { id: 4, title: "UFC on ESPN 70 Smith vs Jones", date: Some("2026-10-03") },
        ];
        let m = |t: &str| match_event(t, "UFC", &events).map(|e| e.id);
        assert_eq!(m("UFC.329.McGregor.vs.Holloway.2.Main.Card.1080p.WEB-DL.H264-nVa"), Some(1));
        assert_eq!(m("UFC Fight Night 285 Prelims 720p WEB h264-VERUM"), Some(2));
        assert_eq!(m("UFC on ESPN 70 Main Card 1080p"), Some(4));
        assert_eq!(m("UFC.2026.07.11.McGregor.vs.Holloway.1080p"), Some(1));
        assert_eq!(m("Dana Whites Contender Series 2026 Week 6 1080p WEB"), Some(3));
        assert_eq!(m("UFC 330 Somebody vs Else 1080p"), None);
        // An event from ESPN, named without its number.
        let espn = [Event { id: 5, title: "UFC Fight Night Procházka vs Stirling", date: Some("2026-11-21") }];
        assert_eq!(match_event("UFC.Fight.Night.294.Prochazka.vs.Stirling.Main.Card.1080p", "UFC", &espn).map(|e| e.id), Some(5));
        assert_eq!(event_type("UFC Fight Night Procházka vs Stirling"), "fightnight");
        assert_eq!(part_of_release("UFC.329.Early.Prelims.1080p"), "Early Prelims");
        assert_eq!(part_of_release("UFC 329 Prelims 1080p"), "Prelims");
        assert_eq!(part_of_release("UFC.329.McGregor.vs.Holloway.Main.Card.1080p"), "Main Card");
        assert_eq!(part_of_release("UFC 329 McGregor vs Holloway 1080p"), "");
        assert_eq!(part_number("ppv", "Main Card"), Some(3));
        assert_eq!(part_number("fightnight", "Main Card"), Some(2));
        assert_eq!(event_type("UFC Fight Night 285 Hernandez vs Rodrigues"), "fightnight");
        assert_eq!(event_type("UFC 329 McGregor vs Holloway 2"), "ppv");
        assert_eq!(search_terms("UFC 329 McGregor vs Holloway 2")[0], "UFC 329");
        assert_eq!(sportarr_id_in("UFC - S2026E26 - pt3 - UFC 329 … - {sportarr-ev-1662647}"), Some("ev-1662647".into()));
        let n = SportsNaming { league_folder: "{Series}".into(), season_folder: "Season {Season}".into(), file: "{Series} - {Season}{Episode}{Part} - {Event Title} - {Quality Full} - {Sportarr Id}".into() };
        let e = EventName { league: "UFC", season: 2026, episode: 26, part_number: Some(3), event_title: "UFC 329 McGregor vs Holloway 2", quality_full: "WEBDL-1080p".into(), event_id: Some("ev-1662647") };
        assert_eq!(event_file(&n, &e), "UFC - S2026E26 - pt3 - UFC 329 McGregor vs Holloway 2 - WEBDL-1080p - {sportarr-ev-1662647}");
        let e = EventName { part_number: None, event_title: "Dana Whites Contender Series season 10 Week 6", episode: 42, event_id: Some("ev-2527261"), ..e };
        assert_eq!(event_file(&n, &e), "UFC - S2026E42 - Dana Whites Contender Series season 10 Week 6 - WEBDL-1080p - {sportarr-ev-2527261}");
    }
}
