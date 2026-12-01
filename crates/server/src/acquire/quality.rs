//! Qualities and reading one from a release title, following Sonarr's and
//! Radarr's quality parser: a source (WEB-DL, WEBRip, Blu-ray, HDTV, DVD,
//! CAM ...), a resolution, and a modifier (Remux, BR-DISK, regional,
//! screener, raw HD).

use matinee_core::QualityDef;
use regex::Regex;
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}

re!(SOURCE, r"(?ix)\b(?:
    (?P<bluray>M?Blu[-_.\ ]?Ray|HDDVD|BD(?:ISO|Mux|25|50)?|UHD-?BD|BR[-_.\ ]?DISK|UHD[-_.\ ]?Blu-?Ray)|
    (?P<webdl>WEB[-_.\ ]?DL(?:mux)?|WEBHD|AmazonHD|iTunesHD|NetflixU?HD|(?:AMZN|NF|DSNP|HMAX|ATVP|PCOK|PMTP|HULU|MAX|iT|STAN|CRAV|DSNY|APTV|ROKU)[-_.\ ]WEB)|
    (?P<webrip>WEB[-_.\ ]?Rip|WEBMux)|
    (?P<web>WEB[-_.\ ](?:[xh][-_.\ ]?26[45]|AVC|HEVC|DDP?[-_.\ ]?[25][-_.\ ]?[01]|AAC|Atmos)|(?:720|1080|2160)p[-_.\ ]WEB|WEB[-_.\ ](?:720|1080|2160)p|WEB$|WEB-[A-Za-z0-9]+$)|
    (?P<hdtv>HDTV)|
    (?P<bdrip>BDRip|BDLight)|
    (?P<brrip>BRRip)|
    (?P<dvdr>DVD-?R|DVD5|DVD9|VIDEO_TS)|
    (?P<dvd>DVD|DVDRip|NTSC|PAL|xvidvd)|
    (?P<dsr>WS[-_.\ ]DSR|DSR)|
    (?P<regional>R[5-6]|REGIONAL)|
    (?P<scr>SCR|SCREENER|DVDSCR|DVDSCREENER|BDSCR)|
    (?P<ts>TS|TELESYNCH?|HD-?TS|PDVD|TSRip|HDTSRip)|
    (?P<tc>TC|TELECINE|HD-?TC)|
    (?P<cam>CAMRip|(?:NEW)?CAM|HD-?CAM(?:Rip)?|HQCAM)|
    (?P<wp>WORKPRINT|WP)|
    (?P<pdtv>PDTV|SDTV|TVRip)
)\b");
re!(REMUX, r"(?i)\b(?:(?:BD|UHD)[-_. ]?)?Remux\b|Blu-?ray[-_. ]?Remux");
re!(BRDISK, r"(?i)\b(?:COMPLETE[-_. ](?:UHD[-_. ])?BLU-?RAY|BDISO|BD25|BD50|BD66|BD100|BDMV|ISO|M2TS)\b");
re!(ENCODED, r"(?i)\b(?:x26[45]|h\.?26[45]|HEVC|AVC|XviD|DivX|AV1|VC-?1)\b");
re!(RAWHD, r"(?i)\b(?:RawHD|Raw[-_. ]HD|1080i[-_. ](?:HDTV|Raw|MPEG-?2)|TrollHD)\b");
re!(RES_2160, r"(?i)\b(?:2160p|3840x2160)\b");
re!(RES_UHD, r"(?i)\b(?:4k|UHD)\b");
re!(RES_1080, r"(?i)\b(?:1080[pi]|1920x1080|1440p|FHD)\b");
re!(RES_720, r"(?i)\b(?:720p|1280x720|960p)\b");
re!(RES_576, r"(?i)\b576[pi]\b");
re!(RES_480, r"(?i)\b(?:480[pi]|640x480|848x480|360p|540p)\b");
re!(LOW_CODEC, r"(?i)\b(?:XviD|DivX)\b");
re!(X26, r"(?i)\b(?:[xh][-_. ]?26[45])\b");
re!(DISC_CODEC, r"(?i)\b(?:AVC|HEVC|VC[-_. ]?1|MVC|MPEG[-_. ]?2|BDMV|ISO)\b");
re!(DISC_WORD, r"(?i)\b(?:Blu[-_. ]?ray|BD|HD[-_. ]?DVD)\b");
// What rules a BR-DISK out (Radarr's list): encodes, rips, containers.
re!(NOT_DISC, r"(?i)\b(?:BDRip|720p|MKV|XviD|WMV|(?:BD)?REMUX|[xh][-_. ]?26[45])\b");
re!(HEVC_1080, r"(?i)\b1080p\b.*\bHEVC\b|\bHEVC\b.*\b1080p\b");

/// A release's quality: its name in Matinee's list, source and resolution.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Parsed {
    pub name: String,
    /// web, webrip, bluray, tv, dvd, cam, telesync, telecine, workprint, unknown
    pub source: String,
    /// remux, brdisk, regional, screener, rawhd or ""
    pub modifier: String,
    pub resolution: u32,
    /// The resolution written in the title (Radarr scores this, even for a CAM).
    pub title_resolution: u32,
}

fn resolution(title: &str) -> u32 {
    if RES_2160.is_match(title) {
        2160
    } else if RES_1080.is_match(title) {
        1080
    } else if RES_720.is_match(title) {
        720
    } else if RES_576.is_match(title) {
        576
    } else if RES_480.is_match(title) {
        480
    } else if RES_UHD.is_match(title) {
        2160
    } else {
        0
    }
}

fn q(name: &str, source: &str, modifier: &str, resolution: u32) -> Parsed {
    Parsed { name: name.into(), source: source.into(), modifier: modifier.into(), resolution, title_resolution: 0 }
}

/// Reads the quality from a release title or file name.
pub fn parse(title: &str) -> Parsed {
    parse_for(title, "series")
}

/// For movies, an untouched Blu-ray (AVC/HEVC without an x264/x265 encode) is
/// a BR-DISK, as Radarr reads it.
pub fn parse_for(title: &str, kind: &str) -> Parsed {
    let mut p = parse_inner(title);
    if kind == "movie" && p.source == "bluray" && p.modifier.is_empty() && DISC_WORD.is_match(title) && DISC_CODEC.is_match(title) && !NOT_DISC.is_match(title) && !HEVC_1080.is_match(title) {
        p = q("BR-DISK", "bluray", "brdisk", 1080);
    }
    p.title_resolution = resolution(&title.replace('_', " "));
    p
}

fn parse_inner(title: &str) -> Parsed {
    let t = title.replace(['_'], " ");
    let res = resolution(&t);
    let remux = REMUX.is_match(&t);
    let caps = SOURCE.captures_iter(&t).collect::<Vec<_>>();
    let has = |g: &str| caps.iter().any(|c| c.name(g).is_some());
    let by_res = |prefix: &str, source: &str, default: u32| -> Parsed {
        let r = if res == 0 { default } else { res };
        let r = if r == 576 && prefix != "Bluray" { 480 } else { r };
        q(&format!("{prefix}-{}p", r), source, "", r)
    };
    if RAWHD.is_match(&t) {
        return q("Raw-HD", "tv", "rawhd", 1080);
    }
    if has("bluray") || has("bdrip") || has("brrip") || remux {
        if remux {
            return match res {
                2160 => q("Remux-2160p", "bluray", "remux", 2160),
                1080 => q("Remux-1080p", "bluray", "remux", 1080),
                _ => q("Unknown", "unknown", "", 0),
            };
        }
        if has("bluray") && BRDISK.is_match(&t) && !ENCODED.is_match(&t) {
            return q("BR-DISK", "bluray", "brdisk", if res == 2160 { 2160 } else { 1080 });
        }
        // A BDRip/BRRip that doesn't say its size is a small encode.
        if res == 0 && (LOW_CODEC.is_match(&t) || !has("bluray")) {
            return q("Bluray-480p", "bluray", "", 480);
        }
        return match res {
            2160 => q("Bluray-2160p", "bluray", "", 2160),
            1080 => q("Bluray-1080p", "bluray", "", 1080),
            576 => q("Bluray-576p", "bluray", "", 576),
            480 => q("Bluray-480p", "bluray", "", 480),
            _ => q("Bluray-720p", "bluray", "", 720),
        };
    }
    if has("webrip") {
        return by_res("WEBRip", "webrip", 480);
    }
    if has("webdl") || has("web") {
        return by_res("WEBDL", "web", 480);
    }
    if has("scr") {
        return q("DVDSCR", "dvd", "screener", 480);
    }
    if has("regional") && !has("hdtv") {
        return q("REGIONAL", "dvd", "regional", 480);
    }
    if has("cam") {
        return q("CAM", "cam", "", 0);
    }
    if has("ts") {
        return q("TELESYNC", "telesync", "", 0);
    }
    if has("tc") {
        return q("TELECINE", "telecine", "", 0);
    }
    if has("wp") {
        return q("WORKPRINT", "workprint", "", 0);
    }
    if has("hdtv") {
        return match res {
            2160 => q("HDTV-2160p", "tv", "", 2160),
            1080 => q("HDTV-1080p", "tv", "", 1080),
            720 => q("HDTV-720p", "tv", "", 720),
            _ => q("SDTV", "tv", "", 480),
        };
    }
    if has("dvdr") {
        return q("DVD-R", "dvd", "remux", 480);
    }
    if has("dvd") {
        return q("DVD", "dvd", "", 480);
    }
    if has("dsr") || has("pdtv") {
        return if res == 720 { q("HDTV-720p", "tv", "", 720) } else { q("SDTV", "tv", "", 480) };
    }
    // No source named: go by resolution, as the apps do (they call it HDTV).
    match res {
        2160 => q("HDTV-2160p", "tv", "", 2160),
        1080 => q("HDTV-1080p", "tv", "", 1080),
        720 => q("HDTV-720p", "tv", "", 720),
        480 | 576 => q("SDTV", "tv", "", 480),
        _ if X26.is_match(&t) => q("SDTV", "tv", "", 480),
        _ => q("Unknown", "unknown", "", 0),
    }
}

/// The built-in qualities, lowest first, with the size limits Sonarr ships
/// (MB per minute) and the 10 MB/min 4K floor from today's setup.
pub fn builtin() -> Vec<QualityDef> {
    let list: [(&str, &str, u32, f64, Option<f64>); 30] = [
        ("Unknown", "unknown", 0, 1.0, Some(199.9)),
        ("WORKPRINT", "workprint", 0, 0.0, Some(100.0)),
        ("CAM", "cam", 0, 0.0, Some(100.0)),
        ("TELESYNC", "telesync", 0, 0.0, Some(100.0)),
        ("TELECINE", "telecine", 0, 0.0, Some(100.0)),
        ("REGIONAL", "dvd", 480, 0.0, Some(100.0)),
        ("DVDSCR", "dvd", 480, 0.0, Some(100.0)),
        ("SDTV", "tv", 480, 2.0, Some(100.0)),
        ("DVD", "dvd", 480, 2.0, Some(100.0)),
        ("DVD-R", "dvd", 480, 0.0, Some(100.0)),
        ("WEBDL-480p", "web", 480, 2.0, Some(100.0)),
        ("WEBRip-480p", "webrip", 480, 2.0, Some(100.0)),
        ("Bluray-480p", "bluray", 480, 2.0, Some(100.0)),
        ("Bluray-576p", "bluray", 576, 2.0, Some(100.0)),
        ("HDTV-720p", "tv", 720, 3.0, Some(125.0)),
        ("WEBDL-720p", "web", 720, 3.0, Some(130.0)),
        ("WEBRip-720p", "webrip", 720, 3.0, Some(130.0)),
        ("Bluray-720p", "bluray", 720, 4.0, Some(130.0)),
        ("HDTV-1080p", "tv", 1080, 4.0, Some(125.0)),
        ("WEBDL-1080p", "web", 1080, 4.0, Some(130.0)),
        ("WEBRip-1080p", "webrip", 1080, 4.0, Some(130.0)),
        ("Bluray-1080p", "bluray", 1080, 4.0, Some(155.0)),
        ("Remux-1080p", "bluray", 1080, 35.0, None),
        ("BR-DISK", "bluray", 1080, 0.0, None),
        ("Raw-HD", "tv", 1080, 4.0, None),
        ("HDTV-2160p", "tv", 2160, 10.0, Some(199.9)),
        ("WEBDL-2160p", "web", 2160, 10.0, None),
        ("WEBRip-2160p", "webrip", 2160, 10.0, None),
        ("Bluray-2160p", "bluray", 2160, 10.0, None),
        ("Remux-2160p", "bluray", 2160, 10.0, None),
    ];
    list.iter()
        .enumerate()
        .map(|(i, (name, source, res, min, max))| QualityDef {
            name: (*name).into(),
            title: (*name).into(),
            source: (*source).into(),
            resolution: *res,
            min_mb_min: *min,
            preferred_mb_min: Some(95.0),
            max_mb_min: *max,
            rank: i as i64,
        })
        .collect()
}

/// Sonarr's name for one of Matinee's qualities (Remux is named differently).
pub fn sonarr_name(name: &str) -> String {
    match name {
        "Remux-1080p" => "Bluray-1080p Remux".into(),
        "Remux-2160p" => "Bluray-2160p Remux".into(),
        n => n.into(),
    }
}

/// And back.
pub fn from_app_name(name: &str) -> String {
    match name {
        "Bluray-1080p Remux" => "Remux-1080p".into(),
        "Bluray-2160p Remux" => "Remux-2160p".into(),
        n => n.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn common_releases() {
        for (title, want) in [
            ("Severance.S02E03.2160p.ATVP.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-FLUX", "WEBDL-2160p"),
            ("Black.Mirror.S03E01.1080p.NF.WEBRip.DDP5.1.x264-NTb", "WEBRip-1080p"),
            ("Show.S01E01.720p.HDTV.x264-KILLERS", "HDTV-720p"),
            ("Show.S01E01.HDTV.x264-LOL", "SDTV"),
            ("Dune.2021.2160p.UHD.BluRay.REMUX.HDR.HEVC.Atmos-EPSiLON", "Remux-2160p"),
            ("Dune.2021.1080p.BluRay.x264-SPARKS", "Bluray-1080p"),
            ("Dune.2021.HDCAM.x264-GRP", "CAM"),
            ("Movie.2023.HDTS.x264", "TELESYNC"),
            ("Movie.2023.DVDRip.XviD-GRP", "DVD"),
            ("Black Mirror S03E01 Nosedive 1080p NF WEB-DL DD 5 1 H 264-playWEB", "WEBDL-1080p"),
            ("Show S01E01 1080p WEB H264-GRP", "WEBDL-1080p"),
            ("Show.S01E01.1080p.x265-GRP", "HDTV-1080p"),
            ("Companion 2025 UHD BluRay 1080p DD Atmos 5 1 DoVi HDR10 x265-SM737", "Bluray-1080p"),
            ("Bill.and.Ted.Face.the.Music.2020.BDRip.x264-SOIGNEUR", "Bluray-480p"),
            ("Black Mirror S03E01 XviD AFG", "Unknown"),
            ("Some.Movie.2019.COMPLETE.UHD.BLURAY-GRP", "BR-DISK"),
        ] {
            assert_eq!(parse(title).name, want, "{title}");
        }
    }
}
