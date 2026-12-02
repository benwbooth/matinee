//! Bazarr's scoring (subliminal's weights), so the same subtitle wins.
//! A hash match alone is the maximum; hearing-impaired only breaks ties.

use crate::indexers::release::{self, Parsed};

/// What a subtitle matched about the video.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Matches {
    pub hash: bool,
    /// Series name (episodes) or movie title.
    pub title: bool,
    pub year: bool,
    pub season: bool,
    pub episode: bool,
    pub source: bool,
    pub release_group: bool,
    pub resolution: bool,
    pub video_codec: bool,
    pub audio_codec: bool,
    pub hearing_impaired: bool,
    pub edition: bool,
}

impl Matches {
    pub fn names(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        for (on, n) in [
            (self.hash, "hash"),
            (self.title, "title"),
            (self.year, "year"),
            (self.season, "season"),
            (self.episode, "episode"),
            (self.source, "source"),
            (self.release_group, "release group"),
            (self.resolution, "resolution"),
            (self.video_codec, "video codec"),
            (self.audio_codec, "audio codec"),
            (self.edition, "edition"),
        ] {
            if on {
                v.push(n);
            }
        }
        v
    }
}

pub const EPISODE_MAX: i64 = 359;
pub const MOVIE_MAX: i64 = 179;

/// The points (Bazarr's numbers) for an episode or a movie.
pub fn points(m: &Matches, episode: bool) -> i64 {
    let max = if episode { EPISODE_MAX } else { MOVIE_MAX };
    // A hash match means it was made from this very file.
    if m.hash {
        return max + i64::from(m.hearing_impaired);
    }
    let mut s = 0;
    if episode {
        s += if m.title { 160 } else { 0 } + if m.year { 90 } else { 0 } + if m.season { 30 } else { 0 } + if m.episode { 30 } else { 0 };
        s += if m.source { 25 } else { 0 } + if m.release_group { 20 } else { 0 };
    } else {
        s += if m.title { 60 } else { 0 } + if m.year { 40 } else { 0 } + if m.source { 30 } else { 0 } + if m.edition { 30 } else { 0 };
        s += if m.release_group { 15 } else { 0 };
    }
    s += i64::from(m.resolution) + i64::from(m.video_codec) + i64::from(m.audio_codec) + i64::from(m.hearing_impaired);
    s.min(max + 1)
}

/// The score as a percentage of the most a subtitle can get (what the minimum-score settings use).
pub fn percent(m: &Matches, episode: bool) -> i64 {
    let max = if episode { EPISODE_MAX } else { MOVIE_MAX };
    (points(m, episode) * 100 / max).min(100)
}

fn same_source(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        let s = s.to_lowercase().replace(['-', ' ', '.'], "");
        match s.as_str() {
            "webdl" | "web" | "webrip" => "web".to_owned(),
            "bluray" | "bdrip" | "brrip" | "remux" => "bluray".to_owned(),
            "hdtv" | "pdtv" => "hdtv".to_owned(),
            other => other.to_owned(),
        }
    };
    !a.is_empty() && norm(a) == norm(b)
}

/// Matches from the subtitle's release name against the video's, given that
/// the provider was asked for this title (and season/episode).
pub fn matches(video: &Parsed, sub_release: &str, hash: bool, asked_by_id: bool, hearing_impaired_wanted: bool, hearing_impaired: bool) -> Matches {
    let s = release::parse(sub_release);
    let episode = !video.episodes.is_empty();
    let same_ep = !episode || (s.season == video.season && video.episodes.iter().any(|e| s.episodes.contains(e))) || (s.season.is_none() && s.episodes.is_empty());
    let named = !s.name.is_empty() && !video.name.is_empty() && (s.name == video.name || s.name.starts_with(&video.name) || video.name.starts_with(&s.name));
    Matches {
        hash,
        // Asked by IMDb id (and season/episode): the provider already matched those.
        title: asked_by_id || named,
        year: asked_by_id || (video.year.is_some() && s.year == video.year),
        season: episode && (asked_by_id || s.season == video.season),
        episode: episode && (asked_by_id || same_ep),
        source: same_source(&video.source, &s.source),
        release_group: !video.group.is_empty() && s.group.eq_ignore_ascii_case(&video.group),
        resolution: video.resolution > 0 && s.resolution == video.resolution,
        video_codec: !video.codec.is_empty() && s.codec.eq_ignore_ascii_case(&video.codec),
        audio_codec: !video.audio.is_empty() && s.audio.eq_ignore_ascii_case(&video.audio),
        hearing_impaired: hearing_impaired == hearing_impaired_wanted,
        edition: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bazarr_numbers() {
        let full = Matches { hash: true, ..Default::default() };
        assert_eq!(percent(&full, true), 100);
        assert_eq!(percent(&full, false), 100);
        // Title, year, season, episode by id: 310/359 = 86%, below Bazarr's 90% default.
        let by_id = Matches { title: true, year: true, season: true, episode: true, ..Default::default() };
        assert_eq!(percent(&by_id, true), 86);
        // Plus source and group: 355/359.
        let close = Matches { source: true, release_group: true, ..by_id.clone() };
        assert_eq!(percent(&close, true), 98);
        // Movies: title + year = 100/179 = 55%; + source and group = 145 = 81%.
        let m = Matches { title: true, year: true, ..Default::default() };
        assert_eq!(percent(&m, false), 55);
        assert_eq!(percent(&Matches { source: true, release_group: true, ..m }, false), 81);
    }

    #[test]
    fn matches_from_release_names() {
        let v = release::parse("Star.Trek.Strange.New.Worlds.S04E02.1080p.WEB.h264-ETHEL");
        let m = matches(&v, "Star.Trek.Strange.New.Worlds.S04E02.1080p.WEB.H264-ETHEL", false, true, false, false);
        assert!(m.source && m.release_group && m.resolution && m.title && m.episode, "{m:?}");
        assert!(percent(&m, true) >= 99);
        let other = matches(&v, "Star.Trek.Strange.New.Worlds.S04E02.720p.HDTV.x264-SYNCOPY", false, true, false, false);
        assert!(!other.release_group && !other.source);
        assert_eq!(percent(&other, true), 86);
    }
}
