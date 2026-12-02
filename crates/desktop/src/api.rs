//! Talking to the Matinee server (blocking; only ever called off the UI
//! thread). Signed in with the same session cookie the web app uses.

use serde_json::{json, Value};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

pub const COOKIE: &str = "matinee_session";

#[derive(Default, Clone)]
pub struct Auth {
    pub server: String,
    pub token: String,
}

pub fn auth() -> &'static RwLock<Auth> {
    static A: OnceLock<RwLock<Auth>> = OnceLock::new();
    A.get_or_init(Default::default)
}

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout_read(Duration::from_secs(60))
            .user_agent(concat!("matinee-desktop/", env!("CARGO_PKG_VERSION")))
            .build()
    })
}

/// "http://host:8797" from whatever was typed ("host", "host:8797/", ...).
pub fn normalize_server(s: &str) -> String {
    let s = s.trim().trim_end_matches('/');
    if s.is_empty() {
        return String::new();
    }
    if s.contains("://") {
        s.to_string()
    } else if s.contains(':') {
        format!("http://{s}")
    } else {
        format!("http://{s}:8797")
    }
}

/// The reply QML gets: {ok, status, data, error}. status 401 means the
/// sign-in is gone.
pub struct Reply {
    pub status: u16,
    pub data: Value,
    pub error: String,
    pub cookie: Option<String>,
}

impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn to_json(&self) -> String {
        json!({ "ok": self.ok(), "status": self.status, "data": self.data, "error": self.error }).to_string()
    }
}

fn plain_error(status: u16, body: &str) -> String {
    let body = body.trim();
    let text = if body.is_empty() || body.len() > 300 || body.starts_with('<') {
        match status {
            401 => "Sign in first.".to_string(),
            403 => "This account can't do that.".to_string(),
            404 => "Not found.".to_string(),
            _ => format!("The server answered {status}."),
        }
    } else {
        body.to_string()
    };
    let mut c = text.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => text,
    }
}

/// One call, signed in as this device (`server` defaults to its own).
pub fn call(method: &str, path: &str, body: Option<&Value>, server: Option<&str>) -> Reply {
    let a = auth().read().map(|a| a.clone()).unwrap_or_default();
    call_as(method, path, body, server.unwrap_or(&a.server), &a.token)
}

/// A form post (qBittorrent's API, passed through by the server), signed in
/// as this device. `fields` is a JSON object of strings.
pub fn call_form(path: &str, fields: &Value) -> Reply {
    let a = auth().read().map(|a| a.clone()).unwrap_or_default();
    let url = format!("{}{path}", a.server);
    let mut req = agent().post(&url);
    if !a.token.is_empty() {
        req = req.set("Cookie", &format!("{COOKIE}={}", a.token));
    }
    let pairs: Vec<(String, String)> = fields
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect())
        .unwrap_or_default();
    let refs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    match req.send_form(&refs) {
        Ok(r) => {
            let status = r.status();
            let text = r.into_string().unwrap_or_default();
            Reply { status, data: serde_json::from_str(&text).unwrap_or(Value::String(text)), error: String::new(), cookie: None }
        }
        Err(ureq::Error::Status(code, r)) => {
            let text = r.into_string().unwrap_or_default();
            Reply { status: code, data: Value::Null, error: plain_error(code, &text), cookie: None }
        }
        Err(e) => Reply { status: 0, data: Value::Null, error: e.to_string(), cookie: None },
    }
}

/// One call to `server` with this session token ("" none).
pub fn call_as(method: &str, path: &str, body: Option<&Value>, server: &str, token: &str) -> Reply {
    let server = server.to_string();
    if server.is_empty() {
        return Reply { status: 0, data: Value::Null, error: "No server set.".into(), cookie: None };
    }
    let url = format!("{server}{path}");
    let mut req = agent().request(method, &url);
    if !token.is_empty() {
        req = req.set("Cookie", &format!("{COOKIE}={token}"));
    }
    let res = match body {
        Some(b) => req.send_json(b.clone()),
        None if method == "GET" || method == "DELETE" => req.call(),
        None => req.send_string(""),
    };
    let resp = match res {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let text = r.into_string().unwrap_or_default();
            return Reply { status: code, data: Value::Null, error: plain_error(code, &text), cookie: None };
        }
        Err(e) => {
            let why = match &e {
                ureq::Error::Transport(t) => t.message().map(str::to_string).unwrap_or_else(|| t.kind().to_string()),
                _ => e.to_string(),
            };
            return Reply { status: 0, data: Value::Null, error: format!("Can't reach {server}: {why}"), cookie: None };
        }
    };
    let status = resp.status();
    let cookie = resp
        .all("set-cookie")
        .into_iter()
        .find_map(|c| c.split(';').next()?.trim().strip_prefix(&format!("{COOKIE}=")).map(str::to_string))
        .filter(|t| !t.is_empty());
    let text = resp.into_string().unwrap_or_default();
    let data = if text.is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap_or(Value::String(text)) };
    Reply { status, data, error: String::new(), cookie }
}

static IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Run `f` on a worker thread; `done` gets its result there too (queue it
/// to the UI thread yourself).
pub fn spawn<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(T) + Send + 'static) {
    use std::sync::atomic::Ordering;
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let v = f();
        IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
        done(v);
    });
}

/// At quit: give calls still on their way (the last resume point) a moment
/// to reach the server.
pub fn settle(max: Duration) {
    let until = std::time::Instant::now() + max;
    while IN_FLIGHT.load(std::sync::atomic::Ordering::SeqCst) > 0 && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers() {
        assert_eq!(normalize_server("ryzen"), "http://ryzen:8797");
        assert_eq!(normalize_server("ryzen:9000/"), "http://ryzen:9000");
        assert_eq!(normalize_server("https://m.example.org/"), "https://m.example.org");
        assert_eq!(normalize_server("  "), "");
    }

    #[test]
    fn errors_read_as_sentences() {
        assert_eq!(plain_error(400, "that user name and password don't match."), "That user name and password don't match.");
        assert_eq!(plain_error(502, "<html>bad gateway</html>"), "The server answered 502.");
        assert_eq!(plain_error(401, ""), "Sign in first.");
    }
}
