//! File and folder names, the way Sonarr and Radarr build them, so imported
//! files sit next to the existing library without renaming anything. The
//! formats default to what the apps use today (System › Settings › Naming).

use crate::AppState;
use regex::Regex;
use std::sync::LazyLock;

static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([^{}:]+?)(?::(0+))?\}").unwrap());
static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\(\d+\)\s*$").unwrap());
// Sonarr collapses a run of the same separator ("..." → ".", "--" → "-").
static REPEATS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.{2,}|-{2,}|_{2,}").unwrap());
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{2,}").unwrap());

/// The naming settings in force.
#[derive(Debug, Clone)]
pub struct Naming {
    pub series_folder: String,
    pub season_folder: String,
    pub specials_folder: String,
    pub episode_standard: String,
    pub episode_daily: String,
    pub episode_anime: String,
    /// extend, duplicate, repeat, scene, range or prefixed_range
    pub multi_style: String,
    pub movie_folder: String,
    pub movie_file: String,
}

impl Naming {
    pub fn from_settings(state: &AppState) -> Naming {
        let t = |k: &str| state.settings.text(k);
        Naming {
            series_folder: t("naming.series_folder"),
            season_folder: t("naming.season_folder"),
            specials_folder: t("naming.specials_folder"),
            episode_standard: t("naming.episode_standard"),
            episode_daily: t("naming.episode_daily"),
            episode_anime: t("naming.episode_anime"),
            multi_style: t("naming.multi_episode_style"),
            movie_folder: t("naming.movie_folder"),
            movie_file: t("naming.movie_file"),
        }
    }
}

/// Characters a file name can't hold, replaced as Sonarr does; colons the
/// "smart" way ("Star Trek: Picard" → "Star Trek - Picard").
pub fn clean(s: &str) -> String {
    let s = s.replace(": ", " - ").replace(':', "-");
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '/' => out.push('+'),
            '<' | '>' | '|' | '"' => {}
            '?' => {}
            '*' => out.push('-'),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// One path segment: cleaned, no doubled spaces, no trailing dots or spaces.
fn segment(s: &str) -> String {
    let s = SPACES.replace_all(s.trim(), " ");
    s.trim_end_matches(['.', ' ']).trim_start().to_owned()
}

fn render(format: &str, value: &dyn Fn(&str, usize) -> Option<String>) -> String {
    let out = TOKEN.replace_all(format, |c: &regex::Captures| {
        let name = c[1].trim();
        let pad = c.get(2).map(|m| m.as_str().len()).unwrap_or(0);
        value(name, pad).unwrap_or_default()
    });
    SPACES.replace_all(&out, " ").trim().to_owned()
}

fn padded(n: i64, pad: usize) -> String {
    format!("{n:0pad$}")
}

/// The quality as it goes in a name ("WEBDL-1080p", "HDTV-720p Proper").
pub fn quality_full(quality: &str, kind: &str, proper: bool, repack: bool) -> String {
    // Shows use Sonarr's names ("Bluray-1080p Remux"), movies Radarr's ("Remux-1080p").
    let q = if kind == "movie" { quality.to_owned() } else { super::quality::sonarr_name(quality) };
    if repack {
        format!("{q} REPACK")
    } else if proper {
        format!("{q} Proper")
    } else {
        q
    }
}

pub struct EpisodeName<'a> {
    pub series_title: &'a str,
    pub series_year: Option<i64>,
    pub series_type: &'a str,
    /// (season, number, title, air date, absolute)
    pub episodes: Vec<(i64, i64, &'a str, Option<&'a str>, Option<i64>)>,
    pub quality_full: String,
    pub release_group: &'a str,
}

/// "Black Doves - S02E06 - Peace Summit WEBDL-1080p" (no extension).
pub fn episode_file(n: &Naming, e: &EpisodeName) -> String {
    let format = match e.series_type {
        "daily" => &n.episode_daily,
        "anime" => &n.episode_anime,
        _ => &n.episode_standard,
    };
    let first = e.episodes.first().copied().unwrap_or((0, 0, "", None, None));
    // A double episode "Emissary (1)" + "(2)" is "Emissary"; different ones are
    // joined with " + ". A single "The Search (1)" keeps its number.
    let multi = e.episodes.len() > 1;
    let titles: Vec<String> = e.episodes.iter().map(|x| if multi { PART.replace(x.2, "").trim().to_owned() } else { x.2.trim().to_owned() }).collect();
    let mut uniq: Vec<String> = Vec::new();
    for t in titles {
        if !uniq.contains(&t) {
            uniq.push(t);
        }
    }
    let joined = uniq.join(" + ");
    let title = REPEATS.replace_all(&joined, |c: &regex::Captures| c[0][..1].to_owned()).into_owned();
    let title = if multi { title } else { title.trim_matches(['.', ' ', '-', '_']).to_owned() };
    let title = if title.trim().is_empty() { "TBA".to_owned() } else { title };
    let numbers = |pad: usize| -> String {
        let eps: Vec<i64> = e.episodes.iter().map(|x| x.1).collect();
        let (a, b) = (eps.first().copied().unwrap_or(0), eps.last().copied().unwrap_or(0));
        let p = |x: i64| padded(x, pad.max(2));
        if eps.len() < 2 {
            return p(a);
        }
        match n.multi_style.as_str() {
            "extend" | "range" => format!("{}-{}", p(a), p(b)),
            "scene" | "prefixed_range" => format!("{}-E{}", p(a), p(b)),
            "repeat" => eps.iter().map(|x| p(*x)).collect::<Vec<_>>().join("E"),
            "duplicate" => eps.iter().map(|x| p(*x)).collect::<Vec<_>>().join(&format!(".S{:02}E", first.0)),
            _ => format!("{}-E{}", p(a), p(b)),
        }
    };
    let value = |name: &str, pad: usize| -> Option<String> {
        Some(match name {
            "Series Title" => clean(e.series_title),
            "Series TitleYear" => clean(&match e.series_year { Some(y) if !e.series_title.ends_with(&format!("({y})")) => format!("{} ({y})", e.series_title), _ => e.series_title.to_owned() }),
            "Series CleanTitle" => clean(e.series_title).replace([' ', '\''], "."),
            "season" => padded(first.0, pad.max(1)),
            "episode" => numbers(pad),
            "absolute" => first.4.map(|a| padded(a, pad.max(1))).unwrap_or_default(),
            "Episode Title" => clean(&title),
            "Episode CleanTitle" => clean(&title).replace(' ', "."),
            "Air-Date" => first.3.unwrap_or_default().to_owned(),
            "Air Date" => first.3.unwrap_or_default().replace('-', " "),
            "Quality Full" => e.quality_full.clone(),
            "Quality Title" => e.quality_full.split(' ').next().unwrap_or_default().to_owned(),
            "Release Group" => e.release_group.to_owned(),
            _ => return None,
        })
    };
    segment(&render(format, &value))
}

/// The series folder ("Star Trek - Voyager").
pub fn series_folder(n: &Naming, title: &str, year: Option<i64>) -> String {
    let value = |name: &str, _: usize| -> Option<String> {
        Some(match name {
            "Series Title" => clean(title),
            "Series TitleYear" => clean(&year.map(|y| format!("{title} ({y})")).unwrap_or_else(|| title.to_owned())),
            "Series Year" | "Release Year" => year.map(|y| y.to_string()).unwrap_or_default(),
            _ => return None,
        })
    };
    segment(&render(&n.series_folder, &value))
}

/// "Season 3" (or the specials folder for season 0).
pub fn season_folder(n: &Naming, season: i64) -> String {
    if season == 0 {
        return segment(&n.specials_folder);
    }
    segment(&render(&n.season_folder, &|name: &str, pad: usize| (name == "season").then(|| padded(season, pad.max(1)))))
}

pub struct MovieName<'a> {
    pub title: &'a str,
    pub year: Option<i64>,
    pub quality_full: String,
    pub release_group: &'a str,
    pub imdb: Option<&'a str>,
    pub tmdb: Option<i64>,
    pub edition: &'a str,
}

fn movie_value(m: &MovieName, name: &str) -> Option<String> {
    Some(match name {
        "Movie Title" => clean(m.title),
        "Movie CleanTitle" => clean(m.title).replace(' ', "."),
        "Movie TitleYear" => clean(&m.year.map(|y| format!("{} ({y})", m.title)).unwrap_or_else(|| m.title.to_owned())),
        "Release Year" => m.year.map(|y| y.to_string()).unwrap_or_default(),
        "Quality Full" => m.quality_full.clone(),
        "Quality Title" => m.quality_full.split(' ').next().unwrap_or_default().to_owned(),
        "Release Group" => m.release_group.to_owned(),
        "ImdbId" | "imdb-id" => m.imdb.unwrap_or_default().to_owned(),
        "TmdbId" | "tmdb-id" => m.tmdb.map(|t| t.to_string()).unwrap_or_default(),
        "Edition Tags" => m.edition.to_owned(),
        _ => return None,
    })
}

/// "Star Trek - Insurrection (1998)".
pub fn movie_folder(n: &Naming, m: &MovieName) -> String {
    segment(&render(&n.movie_folder, &|name, _| movie_value(m, name)))
}

/// "Star Trek - Insurrection (1998) Remux-2160p" (no extension).
pub fn movie_file(n: &Naming, m: &MovieName) -> String {
    let s = render(&n.movie_file, &|name, _| movie_value(m, name));
    // "()" left by an empty token.
    segment(&s.replace("()", "").replace("[]", ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naming() -> Naming {
        Naming {
            series_folder: "{Series Title}".into(),
            season_folder: "Season {season}".into(),
            specials_folder: "Specials".into(),
            episode_standard: "{Series Title} - S{season:00}E{episode:00} - {Episode Title} {Quality Full}".into(),
            episode_daily: "{Series Title} - {Air-Date} - {Episode Title} {Quality Full}".into(),
            episode_anime: "{Series Title} - S{season:00}E{episode:00} - {Episode Title} {Quality Full}".into(),
            multi_style: "prefixed_range".into(),
            movie_folder: "{Movie Title} ({Release Year})".into(),
            movie_file: "{Movie Title} ({Release Year}) {Quality Full}".into(),
        }
    }

    #[test]
    fn like_the_library() {
        let n = naming();
        assert_eq!(series_folder(&n, "Star Trek: The Next Generation", Some(1987)), "Star Trek - The Next Generation");
        assert_eq!(season_folder(&n, 7), "Season 7");
        let e = EpisodeName {
            series_title: "Star Trek: The Next Generation",
            series_year: Some(1987),
            series_type: "standard",
            episodes: vec![(7, 25, "All Good Things... (1)", None, None), (7, 26, "All Good Things... (2)", None, None)],
            quality_full: quality_full("Bluray-1080p", "series", false, false),
            release_group: "",
        };
        assert_eq!(episode_file(&n, &e), "Star Trek - The Next Generation - S07E25-E26 - All Good Things. Bluray-1080p");
        let m = MovieName { title: "Star Trek: Insurrection", year: Some(1998), quality_full: quality_full("Remux-2160p", "movie", false, false), release_group: "", imdb: None, tmdb: None, edition: "" };
        assert_eq!(movie_folder(&n, &m), "Star Trek - Insurrection (1998)");
        assert_eq!(movie_file(&n, &m), "Star Trek - Insurrection (1998) Remux-2160p");
        assert_eq!(quality_full("HDTV-720p", "series", true, false), "HDTV-720p Proper");
    }
}
