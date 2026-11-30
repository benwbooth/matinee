//! Turning qBittorrent's numbers into readable text.

use serde_json::{Map, Value};

pub type T = Map<String, Value>;

pub fn f(t: &T, k: &str) -> f64 {
    t.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

pub fn i(t: &T, k: &str) -> i64 {
    t.get(k).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|x| x as i64))).unwrap_or(0)
}

pub fn s(t: &T, k: &str) -> String {
    t.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

pub fn b(t: &T, k: &str) -> bool {
    t.get(k).and_then(Value::as_bool).unwrap_or(false)
}

pub fn bytes(n: f64) -> String {
    if n < 0.0 {
        return "∞".into();
    }
    let units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut v = n;
    let mut u = 0;
    while v >= 1024.0 && u < units.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 { format!("{v:.0} B") } else if v >= 100.0 { format!("{v:.0} {}", units[u]) } else { format!("{v:.1} {}", units[u]) }
}

pub fn speed(n: f64) -> String {
    if n <= 0.0 { "—".into() } else { format!("{}/s", bytes(n)) }
}

pub fn limit(n: f64) -> String {
    if n <= 0.0 { "∞".into() } else { speed(n) }
}

pub fn duration(secs: i64) -> String {
    if secs < 0 || secs >= 8_640_000 {
        return "∞".into();
    }
    let (d, h, m, s) = (secs / 86400, (secs % 86400) / 3600, (secs % 3600) / 60, secs % 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

pub fn ratio(r: f64) -> String {
    if r < 0.0 || r > 9999.0 { "∞".into() } else { format!("{r:.2}") }
}

pub fn percent(p: f64) -> String {
    if p >= 1.0 { "100%".into() } else { format!("{:.1}%", (p * 1000.0).floor() / 10.0) }
}

/// A Unix time as local date and time; "—" for unset ones.
pub fn date(ts: i64) -> String {
    if ts <= 0 {
        return "—".into();
    }
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ts as f64 * 1000.0));
    let opts = js_sys::Object::new();
    for (k, v) in [("year", "numeric"), ("month", "short"), ("day", "numeric"), ("hour", "numeric"), ("minute", "2-digit")] {
        let _ = js_sys::Reflect::set(&opts, &k.into(), &v.into());
    }
    d.to_locale_string("default", &opts).as_string().unwrap_or_default()
}

/// qBittorrent's state names as people say them, plus a style class.
pub fn state(st: &str) -> (&'static str, &'static str) {
    match st {
        "downloading" => ("Downloading", "dl"),
        "forcedDL" => ("Downloading (forced)", "dl"),
        "metaDL" | "forcedMetaDL" => ("Getting metadata", "dl"),
        "stalledDL" => ("Stalled", "stalled"),
        "queuedDL" => ("Queued", "queued"),
        "pausedDL" | "stoppedDL" => ("Stopped", "stopped"),
        "checkingDL" | "checkingUP" | "checkingResumeData" => ("Checking", "checking"),
        "allocating" => ("Allocating", "checking"),
        "moving" => ("Moving", "checking"),
        "uploading" => ("Seeding", "up"),
        "forcedUP" => ("Seeding (forced)", "up"),
        "stalledUP" => ("Seeding", "seed-idle"),
        "queuedUP" => ("Queued to seed", "queued"),
        "pausedUP" | "stoppedUP" => ("Completed", "done"),
        "error" => ("Error", "error"),
        "missingFiles" => ("Missing files", "error"),
        _ => ("Unknown", "queued"),
    }
}

pub fn is_downloading(st: &str) -> bool {
    matches!(st, "downloading" | "forcedDL" | "metaDL" | "forcedMetaDL" | "stalledDL" | "queuedDL" | "pausedDL" | "stoppedDL" | "checkingDL" | "allocating")
}

pub fn is_stopped(st: &str) -> bool {
    matches!(st, "pausedDL" | "stoppedDL" | "pausedUP" | "stoppedUP")
}

pub fn is_completed(t: &T) -> bool {
    f(t, "progress") >= 1.0
}

pub fn is_active(t: &T) -> bool {
    f(t, "dlspeed") > 0.0 || f(t, "upspeed") > 0.0
}

/// The tracker host of a URL ("tracker.example.org").
pub fn host(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host = rest.split(['/', '?']).next().unwrap_or(rest);
    let host = host.rsplit('@').next().unwrap_or(host);
    host.split(':').next().unwrap_or(host).to_owned()
}

pub fn tags(t: &T) -> Vec<String> {
    s(t, "tags").split(',').map(str::trim).filter(|x| !x.is_empty()).map(str::to_owned).collect()
}
