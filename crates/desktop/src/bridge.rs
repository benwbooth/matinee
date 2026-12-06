//! The Rust <-> C++/QML boundary: the `Matinee` controller QML talks to.
//!
//! Nothing here waits on the network or the disk on the UI thread: every
//! call goes to a worker thread and answers through `asyncReply(key, json)`
//! (qml/Async.qml matches the key to its callback) or a property change.

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    unsafe extern "C++" {
        include!("native_helpers.h");
        fn matinee_create_app();
        fn matinee_run(url: &QString, import_path: &QString) -> i32;
        fn matinee_set_icon_theme(dark: bool);
        fn matinee_grab_windows(path: &QString);
        /// Artwork requests to `server` carry this session cookie.
        fn matinee_set_auth(server: &QString, cookie: &QString);
        /// Keep the screen on while playing (idle inhibit), or let it sleep.
        fn matinee_inhibit_idle(on: bool);
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The server's address ("http://host:8797"; "" not set yet).
        #[qproperty(QString, server)]
        /// Signed in (the session works).
        #[qproperty(bool, signed_in, cxx_name = "signedIn")]
        /// Still finding out whether the saved sign-in works.
        #[qproperty(bool, starting)]
        /// The signed-in profile (GET /api/me) as JSON.
        #[qproperty(QString, me_json, cxx_name = "meJson")]
        /// The app's own settings as JSON.
        #[qproperty(QString, settings_json, cxx_name = "settingsJson")]
        type Matinee = super::MatineeRust;
    }

    impl cxx_qt::Threading for Matinee {}

    #[auto_cxx_name]
    extern "RustQt" {
        /// The answer to a background call: key and {ok, status, data, error}.
        #[qsignal]
        fn async_reply(self: Pin<&mut Matinee>, key: QString, json: QString);
        /// Something to tell the user in plain words. level: info, error.
        #[qsignal]
        fn notify(self: Pin<&mut Matinee>, level: QString, message: QString);

        /// Read the saved server and sign-in and check them.
        #[qinvokable]
        fn start(self: Pin<&mut Matinee>);
        /// Sign in; the answer comes as asyncReply(key, ...). With a
        /// display name: set the server up (its first account, the owner).
        #[qinvokable]
        fn sign_in(self: Pin<&mut Matinee>, key: &QString, server: &QString, user: &QString, password: &QString, display_name: &QString);
        /// Whether a server answers and still needs its first account
        /// (GET /api/setup there): asyncReply(key, {ok, data: {needs_setup}}).
        #[qinvokable]
        fn probe(self: Pin<&mut Matinee>, key: &QString, server: &QString);
        #[qinvokable]
        fn sign_out(self: Pin<&mut Matinee>);
        /// Any API call: method, path ("/api/library/home"), JSON body ("" none).
        #[qinvokable]
        fn request(self: Pin<&mut Matinee>, key: &QString, method: &QString, path: &QString, body: &QString);
        /// A form post (qBittorrent actions through /api/qbit/...): fields is a JSON object.
        #[qinvokable]
        fn post_form(self: Pin<&mut Matinee>, key: &QString, path: &QString, fields: &QString);
        /// The signed-in profile changed (incognito switched): its new JSON.
        #[qinvokable]
        fn set_me(self: Pin<&mut Matinee>, json: &QString);
        /// A server address for a path ("/api/stream/file/3").
        #[qinvokable]
        fn url(self: &Matinee, path: &QString) -> QString;
        /// Artwork through the server's resizing cache (image source URL, width).
        #[qinvokable]
        fn img(self: &Matinee, src: &QString, width: i32) -> QString;
        /// The header mpv sends with every request ("Cookie: ...").
        #[qinvokable]
        fn auth_header(self: &Matinee) -> QString;
        #[qinvokable]
        fn save_settings(self: Pin<&mut Matinee>, json: &QString);
        #[qinvokable]
        fn env(self: &Matinee, name: &QString) -> QString;
        #[qinvokable]
        fn set_icon_theme(self: &Matinee, dark: bool);
        #[qinvokable]
        fn grab_windows(self: &Matinee, path: &QString);
        #[qinvokable]
        fn inhibit_idle(self: &Matinee, on: bool);
        /// This computer's name, for the device list on the server.
        #[qinvokable]
        fn host_name(self: &Matinee) -> QString;
    }
}

use crate::{api, session};
use cxx_qt::Threading;
use cxx_qt_lib::QString;
use serde_json::{json, Value};
use std::pin::Pin;

#[derive(Default)]
pub struct MatineeRust {
    server: QString,
    signed_in: bool,
    starting: bool,
    me_json: QString,
    settings_json: QString,
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

fn host_name() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        if unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) } == 0 {
            let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            let name = String::from_utf8_lossy(&buf[..len]).trim().to_string();
            if !name.is_empty() {
                return name;
            }
        }
    }
    #[cfg(windows)]
    if let Ok(name) = std::env::var("COMPUTERNAME") {
        let name = name.trim().to_string();
        if !name.is_empty() {
            return name;
        }
    }
    if cfg!(target_os = "macos") {
        "macOS".into()
    } else if cfg!(target_os = "windows") {
        "Windows".into()
    } else {
        "Linux".into()
    }
}

impl ffi::Matinee {
    fn set_session(mut self: Pin<&mut Self>, server: &str, token: &str, me: Option<&Value>) {
        if let Ok(mut a) = api::auth().write() {
            a.server = server.to_string();
            a.token = token.to_string();
        }
        let cookie = if token.is_empty() { String::new() } else { format!("{}={token}", api::COOKIE) };
        ffi::matinee_set_auth(&qs(server), &qs(&cookie));
        self.as_mut().set_server(qs(server));
        match me {
            Some(me) => {
                self.as_mut().set_me_json(qs(&me.to_string()));
                self.as_mut().set_signed_in(true);
                // Hearth's Upcoming menu (its calendar feed address).
                let (server, role) = (server.to_string(), me["role"].as_str().unwrap_or_default().to_string());
                std::thread::spawn(move || session::hand_calendar_to_hearth(&server, &role));
            }
            None => {
                self.as_mut().set_signed_in(false);
                self.as_mut().set_me_json(qs("{}"));
            }
        }
    }

    pub fn start(mut self: Pin<&mut Self>) {
        let settings = session::load_settings();
        self.as_mut().set_settings_json(qs(&settings.to_string()));
        let server = api::normalize_server(
            &std::env::var("MATINEE_SERVER").ok().or_else(|| settings["server"].as_str().map(str::to_string)).unwrap_or_default(),
        );
        self.as_mut().set_server(qs(&server));
        if server.is_empty() {
            return;
        }
        self.as_mut().set_starting(true);
        let qt = self.qt_thread();
        api::spawn(
            move || {
                let token = std::env::var("MATINEE_TOKEN").ok().or_else(|| session::load_token(&server).ok());
                let Some(token) = token.filter(|t| !t.is_empty()) else { return (server, String::new(), None, String::new()) };
                if let Ok(mut a) = api::auth().write() {
                    a.server = server.clone();
                    a.token = token.clone();
                }
                let r = api::call("GET", "/api/me", None, None);
                let error = if r.ok() || r.status == 401 { String::new() } else { r.error.clone() };
                let me = r.ok().then_some(r.data);
                (server, token, me, error)
            },
            move |(server, token, me, error)| {
                let _ = qt.queue(move |mut m: Pin<&mut ffi::Matinee>| {
                    // Unreachable (not a refused sign-in): keep the token and say so.
                    let keep = me.is_some() || !error.is_empty();
                    m.as_mut().set_session(&server, if keep { &token } else { "" }, me.as_ref());
                    m.as_mut().set_starting(false);
                    if !error.is_empty() {
                        m.as_mut().notify(qs("error"), qs(&error));
                    }
                });
            },
        );
    }

    pub fn probe(self: Pin<&mut Self>, key: &QString, server: &QString) {
        let server = api::normalize_server(&server.to_string());
        let key = key.to_string();
        let qt = self.qt_thread();
        api::spawn(
            move || api::call_as("GET", "/api/setup", None, &server, ""),
            move |r| {
                let _ = qt.queue(move |mut m: Pin<&mut ffi::Matinee>| m.as_mut().async_reply(qs(&key), qs(&r.to_json())));
            },
        );
    }

    pub fn sign_in(self: Pin<&mut Self>, key: &QString, server: &QString, user: &QString, password: &QString, display_name: &QString) {
        let server = api::normalize_server(&server.to_string());
        let (user, password, key, display) = (user.to_string(), password.to_string(), key.to_string(), display_name.to_string());
        let qt = self.qt_thread();
        api::spawn(
            move || {
                if let Ok(mut a) = api::auth().write() {
                    a.token.clear();
                }
                let r = if display.trim().is_empty() {
                    let os = if cfg!(target_os = "macos") {
                        "macOS"
                    } else if cfg!(target_os = "windows") {
                        "Windows"
                    } else {
                        "Linux"
                    };
                    let device = format!("Matinee for {os} on {}", host_name());
                    let body = json!({ "username": user, "password": password, "device": device });
                    api::call("POST", "/api/login", Some(&body), Some(&server))
                } else {
                    let body = json!({ "username": user, "display_name": display.trim(), "password": password });
                    api::call("POST", "/api/setup", Some(&body), Some(&server))
                };
                if let (true, Some(token)) = (r.ok(), r.cookie.as_deref()) {
                    if let Err(e) = session::store_token(&server, &user, token) {
                        eprintln!("matinee: couldn't keep the sign-in: {e:#}");
                    }
                    let mut s = session::load_settings();
                    s["server"] = json!(server);
                    let _ = session::save_settings(&s);
                }
                (server, r)
            },
            move |(server, r)| {
                let _ = qt.queue(move |mut m: Pin<&mut ffi::Matinee>| {
                    if let (true, Some(token)) = (r.ok(), r.cookie.as_deref()) {
                        m.as_mut().set_session(&server, token, Some(&r.data));
                        let mut s: Value = serde_json::from_str(&m.settings_json().to_string()).unwrap_or(json!({}));
                        s["server"] = json!(server);
                        m.as_mut().set_settings_json(qs(&s.to_string()));
                    }
                    let mut reply = r;
                    if reply.ok() && reply.cookie.is_none() {
                        reply.status = 500;
                        reply.error = "The server didn't start a session.".into();
                    }
                    m.as_mut().async_reply(qs(&key), qs(&reply.to_json()));
                });
            },
        );
    }

    pub fn sign_out(mut self: Pin<&mut Self>) {
        let server = self.server().to_string();
        let token = api::auth().read().map(|a| a.token.clone()).unwrap_or_default();
        self.as_mut().set_session(&server, "", None);
        // Ends the session on the server too.
        std::thread::spawn(move || {
            if !token.is_empty() {
                // The feed this device made for Hearth goes with the sign-in
                // (nobody else was given its address).
                if session::calendar_feed_file().exists() {
                    let _ = api::call_as("DELETE", "/api/calendar/feed", None, &server, &token);
                }
                let _ = api::call_as("POST", "/api/logout", None, &server, &token);
            }
            session::forget_token(&server);
            session::forget_calendar_feed();
        });
    }

    pub fn request(self: Pin<&mut Self>, key: &QString, method: &QString, path: &QString, body: &QString) {
        let (key, method, path, body) = (key.to_string(), method.to_string().to_uppercase(), path.to_string(), body.to_string());
        let qt = self.qt_thread();
        api::spawn(
            move || {
                let body: Option<Value> = if body.trim().is_empty() { None } else { serde_json::from_str(&body).ok() };
                api::call(&method, &path, body.as_ref(), None)
            },
            move |r| {
                let _ = qt.queue(move |mut m: Pin<&mut ffi::Matinee>| {
                    if r.status == 401 && *m.signed_in() {
                        let server = m.server().to_string();
                        m.as_mut().set_session(&server, "", None);
                        m.as_mut().notify(qs("error"), qs("You were signed out. Sign in again to carry on."));
                    }
                    m.as_mut().async_reply(qs(&key), qs(&r.to_json()));
                });
            },
        );
    }

    pub fn post_form(self: Pin<&mut Self>, key: &QString, path: &QString, fields: &QString) {
        let (key, path) = (key.to_string(), path.to_string());
        let fields: Value = serde_json::from_str(&fields.to_string()).unwrap_or(json!({}));
        let qt = self.qt_thread();
        api::spawn(
            move || api::call_form(&path, &fields),
            move |r| {
                let _ = qt.queue(move |mut m: Pin<&mut ffi::Matinee>| m.as_mut().async_reply(qs(&key), qs(&r.to_json())));
            },
        );
    }

    pub fn set_me(self: Pin<&mut Self>, json: &QString) {
        self.set_me_json(json.clone());
    }

    pub fn url(&self, path: &QString) -> QString {
        let p = path.to_string();
        if p.contains("://") {
            return qs(&p);
        }
        qs(&format!("{}{p}", self.server()))
    }

    pub fn img(&self, src: &QString, width: i32) -> QString {
        let src = src.to_string();
        if src.is_empty() {
            return QString::default();
        }
        let enc: String = src.bytes().map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        }).collect();
        qs(&format!("{}/api/img?src={enc}&w={}", self.server(), width.max(1)))
    }

    pub fn auth_header(&self) -> QString {
        let token = api::auth().read().map(|a| a.token.clone()).unwrap_or_default();
        qs(&format!("Cookie: {}={token}", api::COOKIE))
    }

    pub fn save_settings(mut self: Pin<&mut Self>, json: &QString) {
        let v: Value = serde_json::from_str(&json.to_string()).unwrap_or(json!({}));
        self.as_mut().set_settings_json(qs(&v.to_string()));
        std::thread::spawn(move || {
            if let Err(e) = session::save_settings(&v) {
                eprintln!("matinee: couldn't save settings: {e:#}");
            }
        });
    }

    pub fn env(&self, name: &QString) -> QString {
        qs(&std::env::var(name.to_string()).unwrap_or_default())
    }

    pub fn set_icon_theme(&self, dark: bool) {
        ffi::matinee_set_icon_theme(dark);
    }

    pub fn grab_windows(&self, path: &QString) {
        ffi::matinee_grab_windows(path);
    }

    pub fn inhibit_idle(&self, on: bool) {
        ffi::matinee_inhibit_idle(on);
    }

    pub fn host_name(&self) -> QString {
        qs(&host_name())
    }
}
