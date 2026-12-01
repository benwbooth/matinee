//! Secrets at rest (site passwords, cookies, API keys): AES-256-GCM with a
//! key kept in the data folder (`secret.key`, made on first use), so a copy
//! of the database alone doesn't give them away. Values read back without the
//! `enc1:` prefix are plain text from before, and pass through unchanged.

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64ct::{Base64, Encoding};
use std::path::Path;
use std::sync::OnceLock;

const PREFIX: &str = "enc1:";
static CIPHER: OnceLock<Aes256Gcm> = OnceLock::new();

/// Loads (or makes) the key. Called once at startup.
pub fn init(data_dir: &Path) -> anyhow::Result<()> {
    let path = data_dir.join("secret.key");
    let key: Vec<u8> = match std::fs::read(&path) {
        Ok(k) if k.len() == 32 => k,
        _ => {
            let k = Aes256Gcm::generate_key(OsRng).to_vec();
            std::fs::create_dir_all(data_dir).ok();
            std::fs::write(&path, &k)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();
            }
            k
        }
    };
    let _ = CIPHER.set(Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key)));
    Ok(())
}

pub fn is_sealed(v: &str) -> bool {
    v.starts_with(PREFIX)
}

/// Encrypts a value (empty and already-sealed values are left as they are).
pub fn seal(v: &str) -> String {
    let Some(c) = CIPHER.get() else { return v.to_owned() };
    if v.is_empty() || is_sealed(v) {
        return v.to_owned();
    }
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    match c.encrypt(&nonce, v.as_bytes()) {
        Ok(ct) => format!("{PREFIX}{}", Base64::encode_string(&[nonce.as_slice(), &ct].concat())),
        Err(_) => v.to_owned(),
    }
}

/// Decrypts a sealed value; plain values come back unchanged.
pub fn open(v: &str) -> String {
    let (Some(c), Some(b64)) = (CIPHER.get(), v.strip_prefix(PREFIX)) else { return v.to_owned() };
    let Ok(raw) = Base64::decode_vec(b64) else { return String::new() };
    if raw.len() < 12 {
        return String::new();
    }
    let (nonce, ct) = raw.split_at(12);
    c.decrypt(Nonce::from_slice(nonce), ct).ok().and_then(|p| String::from_utf8(p).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("matinee-crypt-{}", std::process::id()));
        super::init(&dir).unwrap();
        let s = super::seal("hunter2");
        assert!(s.starts_with("enc1:") && !s.contains("hunter2"));
        assert_eq!(super::open(&s), "hunter2");
        assert_eq!(super::open("plain"), "plain");
        assert_ne!(super::seal("hunter2"), s, "fresh nonce each time");
        std::fs::remove_dir_all(dir).ok();
    }
}
