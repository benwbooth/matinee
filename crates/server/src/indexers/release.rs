//! Reading a release name: what it is (show/episode or movie/year) and its
//! quality, so search results can be matched to a title and ranked.

use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parsed {
    /// The title part, normalized (lowercase letters and digits, single spaces).
    pub name: String,
    pub year: Option<i64>,
    pub season: Option<i64>,
    /// Last season of a multi-season pack (S01-S03).
    pub season_to: Option<i64>,
    pub episodes: Vec<i64>,
    /// Anime numbering: "[Group] Title - 105 [1080p]".
    pub absolute: Option<i64>,
    /// Season pack / complete series.
    pub pack: bool,
    pub resolution: u32,
    pub source: String,
    pub codec: String,
    pub hdr: Vec<String>,
    pub audio: String,
    pub languages: Vec<String>,
    pub group: String,
    pub proper: bool,
    /// CAM, TS, screener: almost never wanted.
    pub low_quality: bool,
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}

re!(SXXEYY, r"(?i)\bS(\d{1,2})[ ._-]?E(\d{1,3})(?:[ ._-]?-?[ ._-]?E?(\d{1,3}))?\b");
re!(XNOTATION, r"(?i)\b(\d{1,2})x(\d{2,3})\b");
re!(SEASON_RANGE, r"(?i)\bS(\d{1,2})[ ._-]?-[ ._-]?S?(\d{1,2})\b");
re!(SEASON_ONLY, r"(?i)\b(?:S(\d{1,2})|Season[ ._]?(\d{1,2}))\b");
re!(COMPLETE, r"(?i)\b(complete[ ._]series|complete|all[ ._]seasons)\b");
re!(YEAR, r"\b(19[2-9]\d|20[0-4]\d)\b");
re!(RES, r"(?i)\b(2160p|4k|uhd|1080[pi]|720p|576p|480p|360p)\b");
re!(ABSOLUTE, r"(?:\s-\s|\s#|\bE(?:P|p)?\.?\s?)(\d{1,4})(?:v\d)?(?:\s|\[|\(|\.|$)");
re!(LEADING_GROUP, r"^\[([^\]]+)\]\s*");
re!(GROUP, r"-([A-Za-z0-9]+)(?:\.[a-z0-9]{2,4})?(?:\[[^\]]*\])?$");
re!(LOW, r"(?i)\b(cam|camrip|hdcam|ts|telesync|hdts|tc|telecine|scr|screener|dvdscr|workprint)\b");

fn has(title: &str, pat: &str) -> bool {
    Regex::new(&format!(r"(?i)(?:^|[^a-z0-9]){pat}(?:[^a-z0-9]|$)")).map(|r| r.is_match(title)).unwrap_or(false)
}

/// Lowercase letters/digits with single spaces ("Marvel's Agents of S.H.I.E.L.D." → "marvels agents of shield").
pub fn normalize(s: &str) -> String {
    let s = s.to_lowercase().replace('&', " and ").replace(['\'', '’', '`'], "");
    let mut out = String::new();
    let mut last_space = true;
    let chars: Vec<char> = s.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if c.is_alphanumeric() {
            out.push(*c);
            last_space = false;
        } else if *c == '.' && i > 0 && i + 1 < chars.len() && chars[i - 1].is_alphabetic() && chars[i + 1].is_alphabetic() && (i < 2 || !chars[i - 2].is_alphanumeric()) {
            // single letters joined by dots stay together
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_owned()
}

pub fn parse(title: &str) -> Parsed {
    let mut p = Parsed::default();
    // Anime releases start with the group in brackets: "[SubsPlease] Title - 05".
    let lead = LEADING_GROUP.captures(title).map(|c| (c.get(0).unwrap().end(), c[1].to_owned()));
    let (title_full, title) = (title, &title[lead.as_ref().map(|l| l.0).unwrap_or(0)..]);
    // Where the name ends: the first of episode/season/year/resolution markers.
    let mut cut = title.len();
    let mut mark = |m: Option<regex::Match>| {
        if let Some(m) = m {
            cut = cut.min(m.start());
        }
    };
    if let Some(c) = SXXEYY.captures(title) {
        p.season = c[1].parse().ok();
        let a: i64 = c[2].parse().unwrap_or(0);
        p.episodes.push(a);
        if let Some(b) = c.get(3).and_then(|b| b.as_str().parse::<i64>().ok()).filter(|b| *b > a && b - a < 50) {
            p.episodes.extend(a + 1..=b);
        }
        mark(c.get(0));
    } else if let Some(c) = SEASON_RANGE.captures(title) {
        p.season = c[1].parse().ok();
        p.season_to = c[2].parse().ok();
        p.pack = true;
        mark(c.get(0));
    } else if let Some(c) = SEASON_ONLY.captures(title) {
        p.season = c.get(1).or(c.get(2)).and_then(|m| m.as_str().parse().ok());
        p.pack = true;
        mark(c.get(0));
    } else if let Some(c) = XNOTATION.captures(title) {
        p.season = c[1].parse().ok();
        p.episodes.push(c[2].parse().unwrap_or(0));
        mark(c.get(0));
    }
    if p.season.is_none() && p.episodes.is_empty()
        && let Some(c) = ABSOLUTE.captures(title)
        && let Some(n) = c[1].parse::<i64>().ok().filter(|n| !(1900..=2100).contains(n) || c[1].len() < 4) {
            p.absolute = Some(n);
            mark(c.get(0));
        }
    if let Some(m) = COMPLETE.find(title) {
        p.pack = p.episodes.is_empty();
        mark(Some(m));
    }
    // The year: the last plausible one (titles like "2001 A Space Odyssey 1968").
    if let Some(m) = YEAR.find_iter(title).filter(|m| m.start() > 0).last() {
        p.year = m.as_str().parse().ok();
        mark(Some(m));
    }
    if let Some(m) = RES.find(title) {
        p.resolution = match m.as_str().to_lowercase().as_str() {
            "2160p" | "4k" | "uhd" => 2160,
            "1080p" | "1080i" => 1080,
            "720p" => 720,
            "576p" => 576,
            "480p" => 480,
            _ => 360,
        };
        mark(Some(m));
    }
    let name = &title[..cut];
    p.name = normalize(name.trim_end_matches(['(', '[', ' ', '.', '-', '_']));

    p.source = if has(title, "remux") {
        "Remux"
    } else if has(title, "blu-?ray") || has(title, "bd(?:rip)?") || has(title, "brrip") {
        "BluRay"
    } else if has(title, "web-?dl") || has(title, "web") && !has(title, "webrip") {
        "WEB-DL"
    } else if has(title, "web-?rip") {
        "WEBRip"
    } else if has(title, "hdtv") {
        "HDTV"
    } else if has(title, "dvd(?:rip|r|5|9)?") {
        "DVD"
    } else {
        ""
    }
    .to_owned();
    p.codec = if has(title, "(?:x|h)[ .]?265|hevc") {
        "HEVC"
    } else if has(title, "av1") {
        "AV1"
    } else if has(title, "(?:x|h)[ .]?264|avc") {
        "H.264"
    } else if has(title, "xvid|divx") {
        "XviD"
    } else {
        ""
    }
    .to_owned();
    if has(title, "dv|dovi|dolby[ .]?vision") {
        p.hdr.push("DV".into());
    }
    if has(title, "hdr10(?:\\+|p|plus)") {
        p.hdr.push("HDR10+".into());
    } else if has(title, "hdr(?:10)?") {
        p.hdr.push("HDR".into());
    }
    p.audio = [("atmos", "Atmos"), ("truehd", "TrueHD"), ("dts[ .-]?hd(?:[ .-]?ma)?", "DTS-HD"), ("dts[ .-]?x", "DTS:X"), ("dts", "DTS"), ("ddp?(?:5[ .]1|7[ .]1|2[ .]0)?|e-?ac-?3|dd\\+", "Dolby Digital"), ("aac(?:2[ .]0)?", "AAC"), ("opus", "Opus"), ("flac", "FLAC")]
        .iter()
        .find(|(pat, _)| has(title, pat))
        .map(|(_, n)| (*n).to_owned())
        .unwrap_or_default();
    for (pat, lang) in [("multi", "Multi"), ("french|vff|vf2|truefrench", "French"), ("ita|italian", "Italian"), ("german|deutsch", "German"), ("spanish|español|castellano|latino", "Spanish"), ("rus|russian", "Russian"), ("hindi", "Hindi"), ("korean", "Korean"), ("japanese|jpn", "Japanese")] {
        if has(title, pat) {
            p.languages.push(lang.into());
        }
    }
    p.group = match &lead {
        Some((_, g)) => g.clone(),
        None => GROUP.captures(title_full.trim()).map(|c| c[1].to_owned()).unwrap_or_default(),
    };
    p.proper = has(title, "proper|repack");
    p.low_quality = LOW.is_match(title);
    p
}

/// Does this release belong to the title (and episode)?
pub fn matches(p: &Parsed, names: &[String], year: Option<i64>, season: Option<i64>, episode: Option<i64>) -> bool {
    matches_anime(p, names, year, season, episode, None)
}

/// Like `matches`, also accepting anime's absolute numbering ("Title - 105").
pub fn matches_anime(p: &Parsed, names: &[String], year: Option<i64>, season: Option<i64>, episode: Option<i64>, absolute: Option<i64>) -> bool {
    if let (Some(a), Some(pa)) = (absolute, p.absolute)
        && p.season.is_none() {
            return pa == a && names.iter().any(|n| !n.is_empty() && p.name == *n);
        }
    if !names.iter().any(|n| !n.is_empty() && (p.name == *n || p.name.strip_prefix(n.as_str()).is_some_and(|rest| rest.trim().chars().all(|c| c.is_ascii_digit()) && !rest.trim().is_empty() && year.is_some_and(|y| rest.trim() == y.to_string())))) {
        return false;
    }
    match (season, episode) {
        (Some(_), Some(_)) if p.absolute.is_some() && p.season.is_none() => false,
        (Some(s), Some(e)) => match p.season {
            Some(ps) if p.pack => ps <= s && s <= p.season_to.unwrap_or(ps),
            Some(ps) => ps == s && p.episodes.contains(&e),
            None => p.pack, // "Complete series"
        },
        _ => {
            // A movie: no episode markers, and the year within one of the title's.
            p.season.is_none() && p.episodes.is_empty() && match (p.year, year) {
                (Some(a), Some(b)) => (a - b).abs() <= 1,
                _ => true,
            }
        }
    }
}

/// Ranking for streaming, the way Torrentio (Stremio) ordered them, which
/// Ben found put the ones he wanted on top: instant (on Premiumize) first,
/// then by resolution, then by seeders within each resolution. The most
/// seeded release is usually the standard, sensibly sized one most people
/// pick; remuxes and odd encodes have few seeders and sink. Source (Remux,
/// BluRay, WEB-DL…), HDR and the rest only break ties between equal seeds.
pub fn score(p: &Parsed, cached: bool, seeders: Option<i64>, size: u64, pack: bool) -> i64 {
    // Tiers far apart so seeders (at most 1_000_000 here) never cross them.
    let mut s = 0i64;
    if cached {
        s += 1_000_000_000;
    }
    s += match p.resolution {
        2160 => 40_000_000,
        1080 => 30_000_000,
        720 => 20_000_000,
        576 | 480 => 10_000_000,
        0 => 15_000_000,
        _ => 5_000_000,
    };
    // Screeners, cam copies and the like: last.
    if p.low_quality {
        s -= 300_000_000;
    }
    let seeds = seeders.unwrap_or(0).clamp(0, 100_000);
    // Nothing to download it from: below every resolution.
    if !cached && seeds == 0 {
        s -= 100_000_000;
    }
    // Ten points a seeder; the tie-breaks below stay under ten.
    s += seeds * 10;
    s += match p.source.as_str() {
        "Remux" => 5,
        "BluRay" => 4,
        "WEB-DL" => 3,
        "WEBRip" => 2,
        "HDTV" => 1,
        _ => 0,
    };
    if !p.hdr.is_empty() {
        s += 2;
    }
    if p.proper {
        s += 1;
    }
    // Single episodes and known sizes over packs and unknown sizes.
    if pack {
        s -= 3;
    }
    if size == 0 {
        s -= 3;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_rank_like_torrentio() {
        let rank = |name: &str, cached: bool, seeds: i64| score(&parse(name), cached, Some(seeds), 5_000_000_000, false);
        // Within a resolution, the popular web release beats a barely seeded remux.
        assert!(rank("Show.S01E01.1080p.WEB-DL.DDP5.1-GRP", false, 400) > rank("Show.S01E01.1080p.BluRay.REMUX.AVC-GRP", false, 12));
        // Resolution still comes before seeders.
        assert!(rank("Show.S01E01.2160p.WEB-DL-GRP", false, 5) > rank("Show.S01E01.1080p.WEB-DL-GRP", false, 5000));
        // Instant (Premiumize) before everything else; among instant ones, seeders too.
        assert!(rank("Show.S01E01.720p.WEB-DL-GRP", true, 1) > rank("Show.S01E01.2160p.WEB-DL-GRP", false, 900));
        assert!(rank("Show.S01E01.1080p.WEB-DL-A", true, 300) > rank("Show.S01E01.1080p.BluRay.REMUX-B", true, 20));
        // Equal seeders: the source breaks the tie.
        assert!(rank("Show.S01E01.1080p.BluRay.x264-A", false, 50) > rank("Show.S01E01.1080p.WEBRip.x264-B", false, 50));
        // No seeders and not instant: below any resolution that can play.
        assert!(rank("Show.S01E01.480p.WEB-DL-GRP", false, 3) > rank("Show.S01E01.2160p.WEB-DL-GRP", false, 0));
    }

    #[test]
    fn anime_absolute_numbers() {
        let p = parse("[SubsPlease] Sousou no Frieren - 28 (1080p) [ABCD1234].mkv");
        assert_eq!(p.absolute, Some(28));
        assert_eq!(p.name, "sousou no frieren");
        assert_eq!(p.group, "SubsPlease");
        assert_eq!(p.resolution, 1080);
        let names = vec!["sousou no frieren".to_owned()];
        assert!(matches_anime(&p, &names, None, Some(2), Some(0), Some(28)));
        assert!(!matches_anime(&p, &names, None, Some(2), Some(0), Some(27)));
        // Normal releases are unchanged.
        let q = parse("Black.Mirror.S03E01.1080p.WEB-DL-GRP");
        assert_eq!(q.absolute, None);
        assert!(matches(&q, &["black mirror".to_owned()], None, Some(3), Some(1)));
        assert_eq!(parse("Blade Runner 2049 2017 1080p").absolute, None);
    }

    #[test]
    fn episodes_and_quality() {
        let p = parse("Severance.S02E03.Who.Is.Alive.2160p.ATVP.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-FLUX");
        assert_eq!(p.name, "severance");
        assert_eq!((p.season, p.episodes.clone()), (Some(2), vec![3]));
        assert_eq!(p.resolution, 2160);
        assert_eq!(p.source, "WEB-DL");
        assert_eq!(p.codec, "HEVC");
        assert_eq!(p.hdr, vec!["DV".to_owned(), "HDR".to_owned()]);
        assert_eq!(p.audio, "Atmos");
        assert_eq!(p.group, "FLUX");
        assert!(matches(&p, &["severance".into()], Some(2022), Some(2), Some(3)));
        assert!(!matches(&p, &["severance".into()], Some(2022), Some(2), Some(4)));
    }

    #[test]
    fn packs_and_movies() {
        let pack = parse("Severance S01 PROPER MULTI 2160p DV HDR10P WEBRip DDP5 1 Atmos x265 ESPER");
        assert!(pack.pack && pack.season == Some(1));
        assert!(matches(&pack, &["severance".into()], None, Some(1), Some(5)));
        assert_eq!(pack.hdr, vec!["DV".to_owned(), "HDR10+".to_owned()]);
        assert!(pack.languages.contains(&"Multi".to_owned()));
        let range = parse("The.Office.US.S01-S09.1080p.BluRay.x264");
        assert!(matches(&range, &["the office us".into()], None, Some(4), Some(2)));
        let m = parse("Dune.Part.Two.2024.1080p.BluRay.REMUX.AVC.TrueHD.7.1-FGT");
        assert_eq!(m.name, "dune part two");
        assert_eq!(m.year, Some(2024));
        assert_eq!(m.source, "Remux");
        assert!(matches(&m, &["dune part two".into()], Some(2024), None, None));
        assert!(!matches(&m, &["dune".into()], Some(2021), None, None));
        let cam = parse("Dune Part Two 2024 HDCAM x264");
        assert!(cam.low_quality);
        let x = parse("Show 3x07 720p HDTV");
        assert_eq!((x.season, x.episodes.clone()), (Some(3), vec![7]));
        assert_eq!(parse("Marvel's Agents of S.H.I.E.L.D. S01E01 720p").name, "marvels agents of shield");
    }
}
