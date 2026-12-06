//! Matinee for the desktop: browse the home media library and play it with
//! mpv (direct play of every file, Auto Crop, resume points).
//!
//!   matinee-desktop                    open the window
//!   matinee-desktop --title ID         open that title (in the running
//!                                      window when there is one: Hearth's
//!                                      Upcoming menu uses this)
//!   matinee-desktop --show             bring the running window forward
//!                                      (any start does: one Matinee per
//!                                      person; a second one hands over
//!                                      and quits)
//!   matinee-desktop --screenshot FILE  (tests) grab the window and quit;
//!                                      MATINEE_TEST="page=library;wait" runs
//!                                      steps first (qml/Main.qml testSteps)
//!
//! MATINEE_SERVER / MATINEE_TOKEN override the saved server and sign-in
//! (tests); MATINEE_NO_KEYRING keeps the sign-in in a private file.

mod api;
mod bridge;
mod mpv;
mod session;

use bridge::ffi;
use cxx_qt_lib::QString;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => {
                if let Some(p) = args.get(i + 1) {
                    let abs = std::env::current_dir().unwrap_or_default().join(p);
                    std::env::set_var("MATINEE_SCREENSHOT", abs);
                }
                i += 1;
            }
            "--title" => {
                if let Some(id) = args.get(i + 1).filter(|a| a.parse::<i64>().is_ok()) {
                    std::env::set_var("MATINEE_OPEN_TITLE", id);
                }
                i += 1;
            }
            // `title=ID` (as the test steps write it) is the same as --title ID.
            a if a.starts_with("title=") && a[6..].parse::<i64>().is_ok() => std::env::set_var("MATINEE_OPEN_TITLE", &a[6..]),
            // Bring the running window forward (or open it).
            "--show" => std::env::set_var("MATINEE_OPEN_TITLE", "0"),
            "--help" | "-h" => {
                println!("matinee-desktop\n\nBrowse and play your Matinee library. Press F1 in the window for help and shortcuts.");
                return;
            }
            "--version" => {
                println!("matinee-desktop {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            _ => {}
        }
        i += 1;
    }
    // hearth's light/dark mode and accent, so Matinee matches the shell.
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    if let Ok(t) = std::fs::read_to_string(config.join("hearth/settings.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) {
            std::env::set_var("MATINEE_HEARTH", v["appearance"].to_string());
        }
    }
    set_qt_env("QT_QUICK_CONTROLS_STYLE", "Basic");
    // mpv draws through OpenGL (its render API): Qt Quick on OpenGL too.
    set_qt_env("QSG_RHI_BACKEND", "opengl");
    // Its own Qt's plugins first (a desktop QT_PLUGIN_PATH from another Qt
    // build would stop the window from opening). Skip when running from a
    // deployed bundle (macdeployqt/windeployqt), which carries its own Qt.
    let deployed = deployed_bundle();
    if let Some(p) = option_env!("MATINEE_QT_PLUGINS")
        .filter(|_| !deployed)
        .filter(|p| std::path::Path::new(p).is_dir())
    {
        let old = std::env::var("QT_PLUGIN_PATH").unwrap_or_default();
        set_qt_env("QT_PLUGIN_PATH", if old.is_empty() { p.to_string() } else { format!("{p}:{old}") });
    }
    ffi::matinee_create_app();
    let import = option_env!("MATINEE_QT_QML")
        .filter(|_| !deployed)
        .filter(|p| std::path::Path::new(p).exists())
        .unwrap_or("");
    let code = ffi::matinee_run(&QString::from("qrc:/qt/qml/Matinee/qml/Main.qml"), &QString::from(import));
    api::settle(std::time::Duration::from_secs(3));
    std::process::exit(code);
}

/// True when running from a macdeployqt/windeployqt bundle (qt.conf beside
/// the binary, or in Contents/Resources on macOS).
fn deployed_bundle() -> bool {
    let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) else {
        return false;
    };
    dir.join("qt.conf").is_file() || dir.join("../Resources/qt.conf").is_file()
}

/// Sets an environment variable Qt reads while starting, noting what it was
/// (as `__APP_ORIG_<name>`: empty = unset, else "=value") so the C++ side
/// puts it back once the window is loaded: programs this app starts get the
/// desktop's own.
fn set_qt_env(name: &str, value: impl AsRef<std::ffi::OsStr>) {
    let note = format!("__APP_ORIG_{name}");
    if std::env::var_os(&note).is_none() {
        let was = std::env::var_os(name)
            .map(|v| {
                let mut s = std::ffi::OsString::from("=");
                s.push(v);
                s
            })
            .unwrap_or_default();
        std::env::set_var(&note, was);
    }
    std::env::set_var(name, value);
}
