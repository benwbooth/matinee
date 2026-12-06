//! Where this device signs in: the server's address (a small settings
//! file) and the session token (the Secret Service keyring, oo7; a private
//! file when there is no keyring).

use anyhow::{bail, Result};
#[cfg(target_os = "linux")]
use anyhow::anyhow;
use serde_json::{json, Value};
#[cfg(target_os = "linux")]
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            #[cfg(windows)]
            {
                std::env::var_os("APPDATA").map(PathBuf::from)
            }
            #[cfg(not(windows))]
            {
                None
            }
        })
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .unwrap_or_default();
            PathBuf::from(home).join(".config")
        });
    base.join("matinee-desktop")
}

/// The app's own settings (server address, appearance, player choices).
pub fn load_settings() -> Value {
    std::fs::read_to_string(config_dir().join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

pub fn save_settings(v: &Value) -> Result<()> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join("settings.json.new");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    std::fs::rename(tmp, dir.join("settings.json"))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn attrs(server: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", "matinee-desktop"), ("server", server)])
}

fn token_file() -> PathBuf {
    config_dir().join("session")
}

#[cfg(target_os = "linux")]
fn keyring_disabled() -> bool {
    std::env::var_os("MATINEE_NO_KEYRING").is_some()
}

/// Open the keyring. `oo7::Keyring::new()` takes the portal's file keyring
/// whenever GTK_USE_PORTAL=1 is set (Hearth sets it session-wide) and then
/// fails with "Incorrect secret": only a real Flatpak or Snap goes there,
/// everything else talks to the Secret Service directly (as canopy).
#[cfg(target_os = "linux")]
async fn open_keyring() -> oo7::Result<oo7::Keyring> {
    let sandboxed = std::path::Path::new("/.flatpak-info").exists() || std::env::var_os("SNAP").is_some();
    if sandboxed {
        return oo7::Keyring::new().await;
    }
    let service = oo7::dbus::Service::new().await?;
    Ok(oo7::Keyring::DBus(service.default_collection().await?))
}

#[allow(unused_variables)]
pub fn store_token(server: &str, user: &str, token: &str) -> Result<()> {
    #[cfg(target_os = "linux")]
    if !keyring_disabled() {
        let r: Result<()> = futures_lite::future::block_on(async {
            let k = open_keyring().await?;
            k.create_item(&format!("Matinee ({user} on {server})"), &attrs(server), token, true).await?;
            Ok(())
        });
        match r {
            Ok(()) => {
                let _ = std::fs::remove_file(token_file());
                return Ok(());
            }
            Err(e) => eprintln!("matinee: no keyring ({e:#}); keeping the sign-in in a private file"),
        }
    }
    let p = token_file();
    std::fs::create_dir_all(p.parent().unwrap())?;
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&p)?;
    f.write_all(token.as_bytes())?;
    Ok(())
}

#[allow(unused_variables)]
pub fn load_token(server: &str) -> Result<String> {
    if let Ok(t) = std::fs::read_to_string(token_file()) {
        return Ok(t.trim().to_string());
    }
    #[cfg(target_os = "linux")]
    {
        if keyring_disabled() {
            bail!("not signed in");
        }
        return futures_lite::future::block_on(async {
            let k = open_keyring().await?;
            let items = k.search_items(&attrs(server)).await?;
            let it = items.first().ok_or_else(|| anyhow!("not signed in"))?;
            let s = it.secret().await?;
            Ok(String::from_utf8_lossy(s.as_bytes()).into_owned())
        });
    }
    #[cfg(not(target_os = "linux"))]
    bail!("not signed in")
}

#[allow(unused_variables)]
pub fn forget_token(server: &str) {
    let _ = std::fs::remove_file(token_file());
    #[cfg(target_os = "linux")]
    if !keyring_disabled() {
        let _: Result<()> = futures_lite::future::block_on(async {
            let k = open_keyring().await?;
            k.delete(&attrs(server)).await?;
            Ok(())
        });
    }
}

/// Where Hearth's menu bar finds this person's calendar: the private JSON
/// feed address (`{"server", "json"}`, 0600). The feed token is the key, so
/// Hearth needs no sign-in of its own.
pub fn calendar_feed_file() -> PathBuf {
    config_dir().join("calendar-feed.json")
}

/// Signed in: make sure Hearth has a calendar feed address. Makes one only
/// when this person has none yet (a new one would stop an existing one that
/// a phone or calendar app may use). Runs on a worker thread.
pub fn hand_calendar_to_hearth(server: &str, role: &str) {
    if role == "guest" {
        return;
    }
    let path = calendar_feed_file();
    let saved: Option<Value> = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok());
    let info = crate::api::call("GET", "/api/calendar/feed", None, None);
    if !info.ok() {
        return;
    }
    let exists = info.data["exists"].as_bool().unwrap_or(false);
    if exists && saved.as_ref().is_some_and(|s| s["server"].as_str() == Some(server)) {
        return;
    }
    if exists {
        // Made elsewhere (the web app's Calendar page): its address was shown
        // once there and can't be read back; leave it working.
        return;
    }
    let made = crate::api::call("POST", "/api/calendar/feed", None, None);
    let Some(url) = made.data["json"].as_str().filter(|u| made.ok() && !u.is_empty()) else { return };
    let _ = write_private(&path, &json!({ "server": server, "json": url }).to_string());
}

pub fn forget_calendar_feed() {
    let _ = std::fs::remove_file(calendar_feed_file());
}

fn write_private(path: &std::path::Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.new");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(text.as_bytes())?;
    drop(f);
    std::fs::rename(tmp, path)?;
    Ok(())
}
