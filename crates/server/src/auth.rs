//! Passwords, PINs, session cookies, and the extractors that give handlers the
//! signed-in user.

use crate::AppState;
use crate::error::{AppError, AppResult};
use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use axum::extract::FromRequestParts;
use axum::http::HeaderValue;
use axum::http::header::COOKIE;
use axum::http::request::Parts;
use chrono::{TimeDelta, Utc};
use matinee_core::Role;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const SESSION_COOKIE: &str = "matinee_session";
/// A device stays signed in this long after it was last used.
pub const SESSION_LIFETIME: TimeDelta = TimeDelta::days(60);
/// `last_seen` / expiry are only rewritten when this much older, so browsing
/// doesn't turn every request into a database write.
const TOUCH_EVERY: TimeDelta = TimeDelta::minutes(5);

pub fn new_token() -> String {
    hex::encode(rand::random::<[u8; 32]>())
}

pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub fn hash_secret(secret: &str) -> anyhow::Result<String> {
    let salt = SaltString::encode_b64(&rand::random::<[u8; 16]>()).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(Argon2::default()
        .hash_password(secret.as_bytes(), &salt)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .to_string())
}

pub fn verify_secret(hash: &str, secret: &str) -> bool {
    PasswordHash::new(hash)
        .map(|h| Argon2::default().verify_password(secret.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

/// Argon2 is slow on purpose; keep it off the async workers.
pub async fn verify_secret_blocking(hash: String, secret: String) -> bool {
    tokio::task::spawn_blocking(move || verify_secret(&hash, &secret)).await.unwrap_or(false)
}

pub async fn hash_secret_blocking(secret: String) -> AppResult<String> {
    Ok(tokio::task::spawn_blocking(move || hash_secret(&secret)).await.map_err(anyhow::Error::from)??)
}

fn cookie_value<'a>(parts: &'a Parts, name: &str) -> Option<&'a str> {
    parts
        .headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// The `Set-Cookie` value for a new session. `secure` when the request came in
/// over HTTPS (through the TLS proxy).
pub fn session_cookie(token: &str, secure: bool) -> HeaderValue {
    let max_age = SESSION_LIFETIME.num_seconds();
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"
    ))
    .expect("token is hex")
}

pub fn clear_cookie() -> HeaderValue {
    HeaderValue::from_static("matinee_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")
}

pub fn is_https(parts_headers: &axum::http::HeaderMap) -> bool {
    parts_headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https")
}

/// The profile signed in on this device.
#[derive(Debug, Clone)]
pub struct User {
    pub id: i64,
    pub role: Role,
    pub session_id: i64,
}

impl FromRequestParts<AppState> for User {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<User> {
        let token = cookie_value(parts, SESSION_COOKIE).ok_or(AppError::Unauthorized)?;
        let now = Utc::now();
        let row: Option<(i64, i64, String, String)> = sqlx::query_as(
            "SELECT s.id, u.id, u.role, s.last_seen FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = ? AND s.expires_at > ? AND u.disabled = 0",
        )
        .bind(hash_token(token))
        .bind(now.to_rfc3339())
        .fetch_optional(&state.db)
        .await?;
        let (session_id, id, role, last_seen) = row.ok_or(AppError::Unauthorized)?;
        let stale = chrono::DateTime::parse_from_rfc3339(&last_seen)
            .map(|t| now - t.with_timezone(&Utc) > TOUCH_EVERY)
            .unwrap_or(true);
        if stale {
            let now_s = now.to_rfc3339();
            sqlx::query("UPDATE sessions SET last_seen = ?, expires_at = ? WHERE id = ?")
                .bind(&now_s)
                .bind((now + SESSION_LIFETIME).to_rfc3339())
                .bind(session_id)
                .execute(&state.db)
                .await?;
            sqlx::query("UPDATE users SET last_seen = ? WHERE id = ?").bind(&now_s).bind(id).execute(&state.db).await?;
        }
        let role = Role::parse(&role).ok_or_else(|| anyhow::anyhow!("bad role {role:?} in database"))?;
        Ok(User { id, role, session_id })
    }
}

/// A signed-in owner.
pub struct Owner(pub User);

impl FromRequestParts<AppState> for Owner {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<Owner> {
        let user = User::from_request_parts(parts, state).await?;
        if user.role == Role::Owner { Ok(Owner(user)) } else { Err(AppError::Forbidden) }
    }
}

/// Failed password/PIN attempts, per key (a user name, or a session for PINs).
/// Five failures within 15 minutes lock the key until the oldest expires.
#[derive(Default)]
pub struct Throttle {
    failures: std::sync::Mutex<HashMap<String, Vec<Instant>>>,
}

const MAX_FAILURES: usize = 5;
const WINDOW: Duration = Duration::from_secs(15 * 60);

impl Throttle {
    pub fn check(&self, key: &str) -> AppResult<()> {
        let mut map = self.failures.lock().unwrap();
        let list = map.entry(key.to_owned()).or_default();
        list.retain(|t| t.elapsed() < WINDOW);
        if list.len() >= MAX_FAILURES { Err(AppError::TooManyAttempts) } else { Ok(()) }
    }

    pub fn fail(&self, key: &str) {
        self.failures.lock().unwrap().entry(key.to_owned()).or_default().push(Instant::now());
    }

    pub fn clear(&self, key: &str) {
        self.failures.lock().unwrap().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_round_trip() {
        let h = hash_secret("hunter22").unwrap();
        assert!(verify_secret(&h, "hunter22"));
        assert!(!verify_secret(&h, "hunter23"));
        assert!(!verify_secret("not a hash", "hunter22"));
    }

    #[test]
    fn throttle_locks_after_five() {
        let t = Throttle::default();
        for _ in 0..5 {
            t.check("ben").unwrap();
            t.fail("ben");
        }
        assert!(t.check("ben").is_err());
        assert!(t.check("chloe").is_ok());
        t.clear("ben");
        assert!(t.check("ben").is_ok());
    }
}
