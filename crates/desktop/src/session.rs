//! Where this device signs in: the server's address (a small settings
//! file) and the session token (the Secret Service keyring, oo7; a private
//! file when there is no keyring).

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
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

fn attrs(server: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", "matinee-desktop"), ("server", server)])
}

fn token_file() -> PathBuf {
    config_dir().join("session")
}

fn keyring_disabled() -> bool {
    std::env::var_os("MATINEE_NO_KEYRING").is_some()
}

/// Open the keyring. `oo7::Keyring::new()` takes the portal's file keyring
/// whenever GTK_USE_PORTAL=1 is set (Hearth sets it session-wide) and then
/// fails with "Incorrect secret": only a real Flatpak or Snap goes there,
/// everything else talks to the Secret Service directly (as canopy).
async fn open_keyring() -> oo7::Result<oo7::Keyring> {
    let sandboxed = std::path::Path::new("/.flatpak-info").exists() || std::env::var_os("SNAP").is_some();
    if sandboxed {
        return oo7::Keyring::new().await;
    }
    let service = oo7::dbus::Service::new().await?;
    Ok(oo7::Keyring::DBus(service.default_collection().await?))
}

pub fn store_token(server: &str, user: &str, token: &str) -> Result<()> {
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
    use std::os::unix::fs::OpenOptionsExt;
    let p = token_file();
    std::fs::create_dir_all(p.parent().unwrap())?;
    let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&p)?;
    f.write_all(token.as_bytes())?;
    Ok(())
}

pub fn load_token(server: &str) -> Result<String> {
    if let Ok(t) = std::fs::read_to_string(token_file()) {
        return Ok(t.trim().to_string());
    }
    if keyring_disabled() {
        bail!("not signed in");
    }
    futures_lite::future::block_on(async {
        let k = open_keyring().await?;
        let items = k.search_items(&attrs(server)).await?;
        let it = items.first().ok_or_else(|| anyhow!("not signed in"))?;
        let s = it.secret().await?;
        Ok(String::from_utf8_lossy(s.as_bytes()).into_owned())
    })
}

pub fn forget_token(server: &str) {
    let _ = std::fs::remove_file(token_file());
    if !keyring_disabled() {
        let _: Result<()> = futures_lite::future::block_on(async {
            let k = open_keyring().await?;
            k.delete(&attrs(server)).await?;
            Ok(())
        });
    }
}
