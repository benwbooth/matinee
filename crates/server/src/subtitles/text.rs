//! Subtitle text: any encoding in, UTF-8 SubRip out; Bazarr's clean-ups
//! (hearing-impaired tags, common fixes) and time shifts.

use regex::Regex;
use std::sync::LazyLock;

/// Bytes in whatever encoding the uploader used → UTF-8 text.
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.starts_with(b"\xFF\xFE") || bytes.starts_with(b"\xFE\xFF") {
        let (enc, _) = encoding_rs::Encoding::for_bom(bytes).unwrap_or((encoding_rs::UTF_16LE, 2));
        return enc.decode(bytes).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_owned();
    }
    let mut det = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    det.feed(bytes, true);
    det.guess(None, chardetng::Utf8Detection::Deny).decode(bytes).0.into_owned()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

/// srt, ass/ssa or vtt, from the contents.
pub fn format_of(text: &str) -> &'static str {
    let t = text.trim_start();
    if t.starts_with("WEBVTT") {
        "vtt"
    } else if t.starts_with("[Script Info]") || t.contains("[Events]") {
        "ass"
    } else {
        "srt"
    }
}

static TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,2}):(\d{2}):(\d{2})[,.](\d{1,3})\s*-->\s*(\d{1,2}):(\d{2}):(\d{2})[,.](\d{1,3})").unwrap());

fn ms(h: &str, m: &str, s: &str, f: &str) -> i64 {
    let frac: i64 = format!("{f:0<3}")[..3].parse().unwrap_or(0);
    h.parse::<i64>().unwrap_or(0) * 3_600_000 + m.parse::<i64>().unwrap_or(0) * 60_000 + s.parse::<i64>().unwrap_or(0) * 1000 + frac
}

/// SubRip or WebVTT cues.
pub fn parse_srt(text: &str) -> Vec<Cue> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = Vec::new();
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some(i) = lines.iter().position(|l| TIME.is_match(l)) else { continue };
        let c = TIME.captures(lines[i]).unwrap();
        let body = lines[i + 1..].join("\n").trim().to_owned();
        if body.is_empty() {
            continue;
        }
        out.push(Cue { start_ms: ms(&c[1], &c[2], &c[3], &c[4]), end_ms: ms(&c[5], &c[6], &c[7], &c[8]), text: body });
    }
    out
}

fn stamp(ms: i64, sep: char) -> String {
    let ms = ms.max(0);
    format!("{:02}:{:02}:{:02}{sep}{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn write_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, stamp(c.start_ms, ','), stamp(c.end_ms, ','), c.text));
    }
    out
}

static ASS_TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(Dialogue:\s*[^,]*,)(\d+):(\d{2}):(\d{2})\.(\d{2}),(\d+):(\d{2}):(\d{2})\.(\d{2}),").unwrap());

/// Moves every line by `delta_ms` (negative = earlier). Keeps the format.
pub fn shift(text: &str, delta_ms: i64) -> String {
    match format_of(text) {
        "ass" => text
            .lines()
            .map(|l| match ASS_TIME.captures(l) {
                Some(c) => {
                    let a = ms(&c[2], &c[3], &c[4], &format!("{}0", &c[5])) + delta_ms;
                    let b = ms(&c[6], &c[7], &c[8], &format!("{}0", &c[9])) + delta_ms;
                    let t = |v: i64| {
                        let v = v.max(0);
                        format!("{}:{:02}:{:02}.{:02}", v / 3_600_000, v / 60_000 % 60, v / 1000 % 60, v % 1000 / 10)
                    };
                    format!("{}{},{},{}", &c[1], t(a), t(b), &l[c[0].len()..])
                }
                None => l.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        f => {
            let sep = if f == "vtt" { '.' } else { ',' };
            TIME.replace_all(text, |c: &regex::Captures| {
                format!("{} --> {}", stamp(ms(&c[1], &c[2], &c[3], &c[4]) + delta_ms, sep), stamp(ms(&c[5], &c[6], &c[7], &c[8]) + delta_ms, sep))
            })
            .into_owned()
        }
    }
}

static ASS_TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{[^}]*\}").unwrap());

/// The dialogue lines of an ASS/SSA subtitle as plain cues.
pub fn ass_cues(text: &str) -> Vec<Cue> {
    let mut fields: Vec<String> = Vec::new();
    let mut out = Vec::new();
    let mut in_events = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_events = l.eq_ignore_ascii_case("[events]");
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(f) = l.strip_prefix("Format:") {
            fields = f.split(',').map(|x| x.trim().to_lowercase()).collect();
            continue;
        }
        let Some(d) = l.strip_prefix("Dialogue:") else { continue };
        if fields.is_empty() {
            fields = ["layer", "start", "end", "style", "name", "marginl", "marginr", "marginv", "effect", "text"].iter().map(|s| s.to_string()).collect();
        }
        let parts: Vec<&str> = d.splitn(fields.len(), ',').collect();
        let at = |name: &str| fields.iter().position(|f| f == name).and_then(|i| parts.get(i)).map(|s| s.trim()).unwrap_or("");
        let t = |s: &str| {
            let p: Vec<&str> = s.split([':', '.']).collect();
            if p.len() < 4 { return None; }
            Some(ms(p[0], p[1], p[2], &format!("{}0", p[3])))
        };
        let (Some(a), Some(b)) = (t(at("start")), t(at("end"))) else { continue };
        let body = ASS_TAGS.replace_all(at("text"), "").replace("\\N", "\n").replace("\\n", "\n").replace("\\h", " ");
        if !body.trim().is_empty() {
            out.push(Cue { start_ms: a, end_ms: b, text: body.trim().to_owned() });
        }
    }
    out.sort_by_key(|c| c.start_ms);
    out
}

static HI_BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\[(][^\])\n]{1,60}[\])]").unwrap());
static HI_SPEAKER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(-?\s*)[A-Z][A-Z0-9 .'#-]{1,30}:\s*").unwrap());
static MUSIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^[♪♫#\s]+$").unwrap());

/// Bazarr's "remove hearing-impaired tags": [door slams], (laughs), JOHN:.
pub fn remove_hi(cues: Vec<Cue>) -> Vec<Cue> {
    cues.into_iter()
        .filter_map(|mut c| {
            let t = HI_BRACKETS.replace_all(&c.text, "");
            let t = HI_SPEAKER.replace_all(&t, "$1");
            let t = MUSIC.replace_all(&t, "");
            let lines: Vec<&str> = t.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "-").collect();
            if lines.is_empty() {
                return None;
            }
            c.text = lines.join("\n");
            Some(c)
        })
        .collect()
}

static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]{2,}").unwrap());
static SPACE_PUNCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" +([,.!?:;])").unwrap());

/// Bazarr's "common fixes": stray spaces, empty lines, ads at the edges,
/// overlapping or backwards times.
pub fn common_fixes(cues: Vec<Cue>) -> Vec<Cue> {
    let ad = |t: &str| {
        let l = t.to_lowercase();
        ["opensubtitles", "subscene", "addic7ed", "sync & corrections", "synced and corrected", "subtitles by", "www.", "advertise your product"].iter().any(|a| l.contains(a))
    };
    let n = cues.len();
    let mut out: Vec<Cue> = cues
        .into_iter()
        .enumerate()
        .filter(|(i, c)| !((*i < 3 || *i + 3 >= n) && ad(&c.text)))
        .map(|(_, mut c)| {
            let t = SPACES.replace_all(&c.text, " ");
            let t = SPACE_PUNCT.replace_all(&t, "$1");
            c.text = t.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
            if c.end_ms <= c.start_ms {
                c.end_ms = c.start_ms + 1000;
            }
            c
        })
        .filter(|c| !c.text.is_empty())
        .collect();
    out.sort_by_key(|c| c.start_ms);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRT: &str = "1\r\n00:00:01,000 --> 00:00:02,500\r\n[DOOR SLAMS]\r\nJOHN: Hello  there .\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\n(laughs)\r\n\r\n3\r\n00:00:05,000 --> 00:00:06,000\r\nSubtitles by www.example.org\r\n";

    #[test]
    fn decodes_legacy_text() {
        // "café" in Windows-1252.
        assert_eq!(decode(b"caf\xe9 au lait, tr\xe8s bien"), "café au lait, très bien");
        assert_eq!(decode("\u{feff}plain".as_bytes()), "plain");
    }

    #[test]
    fn cleans_and_shifts() {
        let cues = parse_srt(SRT);
        assert_eq!(cues.len(), 3);
        let cleaned = common_fixes(remove_hi(cues));
        assert_eq!(cleaned.len(), 1, "{cleaned:?}");
        assert_eq!(cleaned[0].text, "Hello there.");
        let out = write_srt(&cleaned);
        assert!(out.starts_with("1\n00:00:01,000 --> 00:00:02,500\nHello there.\n"));
        assert!(shift(&out, -1500).contains("00:00:00,000 --> 00:00:01,000"));
        let ass = "[Events]\nDialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,Hi";
        assert_eq!(shift(ass, 1000).lines().nth(1).unwrap(), "Dialogue: 0,0:00:02.00,0:00:03.50,Default,,0,0,0,,Hi");
        let a = ass_cues("[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,{\\i1}Hi\\Nthere, you");
        assert_eq!(a, [Cue { start_ms: 1000, end_ms: 2500, text: "Hi\nthere, you".into() }]);
    }
}
