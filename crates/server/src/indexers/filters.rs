//! Cardigann filters: small text transforms applied to keywords and fields.
//! Unknown filters leave the text alone (and are logged once by the caller).

use super::template::{dotnet_regex, re_replace, render, Vars};
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use regex::Regex;
use serde_yaml::Value as Y;

/// The filter's arguments as strings (a single scalar or a list).
pub fn args(a: &Y) -> Vec<String> {
    match a {
        Y::Sequence(s) => s.iter().map(scalar).collect(),
        Y::Null => Vec::new(),
        other => vec![scalar(other)],
    }
}

pub fn scalar(v: &Y) -> String {
    match v {
        Y::String(s) => s.clone(),
        Y::Number(n) => n.to_string(),
        Y::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// Applies one filter. Returns None for a filter this engine doesn't know.
pub fn apply(name: &str, a: &[String], s: &str, vars: &Vars) -> Option<String> {
    let a0 = a.first().map(String::as_str).unwrap_or("");
    let a1 = a.get(1).map(String::as_str).unwrap_or("");
    Some(match name {
        "querystring" => {
            let q = s.split_once('?').map(|(_, q)| q).unwrap_or(s);
            url::form_urlencoded::parse(q.as_bytes()).find(|(k, _)| k == a0).map(|(_, v)| v.into_owned()).unwrap_or_default()
        }
        "regexp" => match Regex::new(&dotnet_regex(a0)) {
            Ok(re) => re.captures(s).and_then(|c| c.get(1).or_else(|| c.get(0))).map(|m| m.as_str().to_owned()).unwrap_or_default(),
            Err(_) => s.to_owned(),
        },
        "re_replace" => re_replace(s, a0, &render(a1, vars)),
        "replace" => s.replace(a0, a1),
        "split" => {
            let parts: Vec<&str> = s.split(a0).collect();
            let i: i64 = a1.parse().unwrap_or(0);
            let i = if i < 0 { parts.len() as i64 + i } else { i };
            parts.get(i.max(0) as usize).copied().unwrap_or("").to_owned()
        }
        "trim" => if a0.is_empty() { s.trim().to_owned() } else { s.trim_matches(|c| a0.contains(c)).to_owned() },
        "prepend" => format!("{}{s}", render(a0, vars)),
        "append" => format!("{s}{}", render(a0, vars)),
        "tolower" => s.to_lowercase(),
        "toupper" => s.to_uppercase(),
        "urldecode" => url::form_urlencoded::parse(format!("x={s}").as_bytes()).next().map(|(_, v)| v.into_owned()).unwrap_or_default(),
        "urlencode" => url::form_urlencoded::byte_serialize(s.as_bytes()).collect(),
        "htmldecode" => html_decode(s),
        "htmlencode" => s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;"),
        "diacritics" => strip_diacritics(s),
        "validfilename" => s.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect(),
        "dateparse" | "timeparse" => parse_date_fmt(s, a0).map(|d| d.to_rfc3339()).unwrap_or_else(|| s.to_owned()),
        "timeago" | "reltime" => relative_date(s).map(|d| d.to_rfc3339()).unwrap_or_else(|| s.to_owned()),
        "fuzzytime" => fuzzy_date(s).map(|d| d.to_rfc3339()).unwrap_or_else(|| s.to_owned()),
        "strdump" | "hexdump" => s.to_owned(),
        "validate" => {
            let allowed: Vec<String> = a0.split(',').map(|x| x.trim().to_lowercase()).collect();
            s.split(|c: char| c == ',' || c.is_whitespace()).filter(|w| allowed.contains(&w.to_lowercase())).collect::<Vec<_>>().join(", ")
        }
        "jsonjoinarray" => s.to_owned(),
        // Row filter, handled by the engine; as a text filter it's a no-op.
        "andmatch" => s.to_owned(),
        _ => return None,
    })
}

pub fn html_decode(s: &str) -> String {
    let mut out = s.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'");
    let re = Regex::new(r"&#(x?)([0-9a-fA-F]+);").unwrap();
    out = re
        .replace_all(&out, |c: &regex::Captures| {
            let n = if &c[1] == "x" { u32::from_str_radix(&c[2], 16).ok() } else { c[2].parse().ok() };
            n.and_then(char::from_u32).map(String::from).unwrap_or_default()
        })
        .into_owned();
    out.replace("&amp;", "&")
}

fn strip_diacritics(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            'ý' | 'ÿ' => 'y',
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'A',
            'È' | 'É' | 'Ê' | 'Ë' => 'E',
            'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => 'O',
            'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
            'Ç' => 'C',
            'Ñ' => 'N',
            c => c,
        })
        .collect()
}

/// A .NET or Go date layout turned into a chrono format string.
fn chrono_format(layout: &str) -> String {
    if layout.contains("2006") || layout.contains("Jan") && layout.contains("02") {
        // Go reference layout.
        let mut f = layout.to_owned();
        for (g, c) in [("2006", "%Y"), ("January", "%B"), ("Jan", "%b"), ("Monday", "%A"), ("Mon", "%a"), ("MST", "%Z"), ("-07:00", "%:z"), ("-0700", "%z"), ("15", "%H"), ("01", "%m"), ("02", "%d"), ("03", "%I"), ("04", "%M"), ("05", "%S"), ("PM", "%p"), ("06", "%y"), ("_2", "%e")] {
            f = f.replace(g, c);
        }
        return f;
    }
    // .NET custom format.
    let mut out = String::new();
    let chars: Vec<char> = layout.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        let tok: String = std::iter::repeat_n(c, n).collect();
        out.push_str(match tok.as_str() {
            "yyyy" => "%Y",
            "yy" => "%y",
            "MMMM" => "%B",
            "MMM" => "%b",
            "MM" | "M" => "%m",
            "dddd" => "%A",
            "ddd" => "%a",
            "dd" | "d" => "%d",
            "HH" | "H" => "%H",
            "hh" | "h" => "%I",
            "mm" | "m" => "%M",
            "ss" | "s" => "%S",
            "tt" => "%p",
            "zzz" => "%:z",
            "zz" | "z" => "%z",
            "fff" | "ff" | "f" => "%3f",
            _ => {
                if c == '\'' {
                    i += n;
                    continue;
                }
                out.push_str(&tok);
                i += n;
                continue;
            }
        });
        i += n;
    }
    out
}

pub fn parse_date_fmt(s: &str, layout: &str) -> Option<DateTime<Utc>> {
    let f = chrono_format(layout);
    let s = s.trim();
    if let Ok(d) = DateTime::parse_from_str(s, &f) {
        return Some(d.with_timezone(&Utc));
    }
    if let Ok(d) = NaiveDateTime::parse_from_str(s, &f) {
        return Some(Utc.from_utc_datetime(&d));
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, &f) {
        return d.and_hms_opt(0, 0, 0).map(|d| Utc.from_utc_datetime(&d));
    }
    parse_any_date(s)
}

/// "3 days ago", "1 month ago", "2 hours", "Last Month".
pub fn relative_date(s: &str) -> Option<DateTime<Utc>> {
    let lower = s.to_lowercase();
    let re = Regex::new(r"(\d+(?:\.\d+)?)\s*(sec|min|hour|hr|day|week|month|mo|year|yr)").unwrap();
    let mut total = Duration::zero();
    let mut found = false;
    for c in re.captures_iter(&lower) {
        let n: f64 = c[1].parse().ok()?;
        let unit = match &c[2] {
            "sec" => 1.0,
            "min" => 60.0,
            "hour" | "hr" => 3600.0,
            "day" => 86400.0,
            "week" => 604800.0,
            "month" | "mo" => 2_592_000.0,
            _ => 31_536_000.0,
        };
        total += Duration::seconds((n * unit) as i64);
        found = true;
    }
    if !found {
        return fuzzy_date(s);
    }
    Some(Utc::now() - total)
}

pub fn fuzzy_date(s: &str) -> Option<DateTime<Utc>> {
    let lower = s.trim().to_lowercase();
    let now = Utc::now();
    if lower.starts_with("today") || lower.starts_with("now") || lower == "just now" {
        return Some(now);
    }
    if lower.starts_with("yesterday") {
        return Some(now - Duration::days(1));
    }
    if lower.starts_with("last month") {
        return Some(now - Duration::days(30));
    }
    if lower.starts_with("last year") {
        return Some(now - Duration::days(365));
    }
    if lower.contains("ago") {
        return relative_date(&lower.replace("ago", ""));
    }
    parse_any_date(s)
}

/// Unix seconds, RFC 3339, or the usual date shapes.
pub fn parse_any_date(s: &str) -> Option<DateTime<Utc>> {
    let s = s.trim();
    if let Ok(n) = s.parse::<i64>() {
        return Utc.timestamp_opt(if n > 100_000_000_000 { n / 1000 } else { n }, 0).single();
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d.with_timezone(&Utc));
    }
    if let Ok(d) = DateTime::parse_from_rfc2822(s) {
        return Some(d.with_timezone(&Utc));
    }
    for f in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M", "%d.%m.%Y %H:%M", "%m/%d/%Y %H:%M:%S", "%Y/%m/%d %H:%M"] {
        if let Ok(d) = NaiveDateTime::parse_from_str(s, f) {
            return Some(Utc.from_utc_datetime(&d));
        }
    }
    for f in ["%Y-%m-%d", "%d.%m.%Y", "%m/%d/%Y", "%Y/%m/%d", "%d %b %Y", "%b %d, %Y", "%d-%m-%Y"] {
        if let Ok(d) = NaiveDate::parse_from_str(s, f) {
            return d.and_hms_opt(0, 0, 0).map(|d| Utc.from_utc_datetime(&d));
        }
    }
    None
}

/// "1.4 GB", "700 MiB", "1,234,567", "2.3G" → bytes.
pub fn parse_size(s: &str) -> u64 {
    let s = s.trim().replace(',', "").replace('\u{a0}', " ");
    let re = Regex::new(r"(?i)([\d.]+)\s*([kmgtp]?)(i?)(b|o|bytes?)?\b").unwrap();
    let Some(c) = re.captures(&s) else { return 0 };
    let n: f64 = c[1].parse().unwrap_or(0.0);
    let mult = match c[2].to_ascii_lowercase().as_str() {
        "k" => 1024f64,
        "m" => 1024f64.powi(2),
        "g" => 1024f64.powi(3),
        "t" => 1024f64.powi(4),
        "p" => 1024f64.powi(5),
        _ => 1.0,
    };
    (n * mult) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_filters() {
        let v = Vars::default();
        assert_eq!(apply("regexp", &["/(.+?)-torrent-\\d+\\.html".into()], "/Dune-2021-torrent-123.html", &v).unwrap(), "Dune-2021");
        assert_eq!(apply("re_replace", &["-".into(), " ".into()], "Dune-2021", &v).unwrap(), "Dune 2021");
        assert_eq!(apply("split", &["-".into(), "0".into()], "3 days ago - x", &v).unwrap(), "3 days ago ");
        assert_eq!(apply("querystring", &["id".into()], "/view?id=77&x=1", &v).unwrap(), "77");
        assert_eq!(apply("re_replace", &["(?i)\\bSeason[\\s\\.]+(\\d{1,2})\\b".into(), "S$1".into()], "Show Season 12", &v).unwrap(), "Show S12");
        assert!(apply("nosuchfilter", &[], "x", &v).is_none());
    }

    #[test]
    fn sizes_and_dates() {
        assert_eq!(parse_size("1.5 GB"), 1_610_612_736);
        assert_eq!(parse_size("700 MiB"), 734_003_200);
        assert_eq!(parse_size("1234"), 1234);
        assert!(parse_date_fmt("2024-05-01 10:00:00 +08:00", "yyyy-MM-dd HH:mm:ss zzz").is_some());
        assert!(relative_date("3 days ago").is_some());
        assert!(parse_any_date("1700000000").is_some());
    }
}
