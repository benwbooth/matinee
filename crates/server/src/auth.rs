//! Passwords, PINs, session cookies, and the extractors that give handlers the
//! signed-in user.

use crate::AppState;
use crate::error::{AppError, AppResult};
use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use axum::extract::FromRequestParts;
use axum::http::HeaderValue;
use axum::http::header::{AUTHORIZATION, COOKIE};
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
    /// 0 when the request came with an access token instead of a session.
    pub session_id: i64,
    /// Private mode is on for this device (only ever for owners and adults).
    pub private: bool,
}

impl User {
    /// Whether what this person watches is recorded. Kids and guests always
    /// are, whatever the session says: family rules and the parents'
    /// activity view depend on it.
    pub fn tracked(&self) -> bool {
        !self.private || !Self::may_go_private(self.role)
    }

    /// Only grown-ups with their own say can switch private mode on.
    pub fn may_go_private(role: Role) -> bool {
        matches!(role, Role::Owner | Role::Adult)
    }
}

/// Access tokens look like `mt_<hex>` so they're easy to spot in configs.
pub const TOKEN_PREFIX: &str = "mt_";

/// A request with `Authorization: Bearer mt_…`: the token's account.
async fn token_user(parts: &Parts, state: &AppState) -> AppResult<Option<User>> {
    let Some(token) = parts
        .headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
    else {
        return Ok(None);
    };
    let row: Option<(i64, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT t.id, u.id, u.role, t.last_used FROM api_tokens t JOIN users u ON u.id = t.user_id
         WHERE t.token_hash = ? AND u.disabled = 0",
    )
    .bind(hash_token(token.trim()))
    .fetch_optional(&state.db)
    .await?;
    let (token_id, id, role, last_used) = row.ok_or(AppError::Unauthorized)?;
    let now = Utc::now();
    let stale = last_used
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
        .is_none_or(|t| now - t.with_timezone(&Utc) > TOUCH_EVERY);
    if stale {
        sqlx::query("UPDATE api_tokens SET last_used = ? WHERE id = ?")
            .bind(now.to_rfc3339())
            .bind(token_id)
            .execute(&state.db)
            .await?;
    }
    let role = Role::parse(&role).ok_or_else(|| anyhow::anyhow!("bad role {role:?} in database"))?;
    Ok(Some(User { id, role, session_id: 0, private: false }))
}

impl FromRequestParts<AppState> for User {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<User> {
        if let Some(user) = token_user(parts, state).await? {
            return Ok(user);
        }
        let token = cookie_value(parts, SESSION_COOKIE).ok_or(AppError::Unauthorized)?;
        session_user(state, &token).await
    }
}

/// The account behind a session token (web cookie or a Jellyfin app's token),
/// keeping the session alive while it's used.
pub async fn session_user(state: &AppState, token: &str) -> AppResult<User> {
    {
        let now = Utc::now();
        let row: Option<(i64, i64, String, String, bool)> = sqlx::query_as(
            "SELECT s.id, u.id, u.role, s.last_seen, s.private FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = ? AND s.expires_at > ? AND u.disabled = 0",
        )
        .bind(hash_token(token))
        .bind(now.to_rfc3339())
        .fetch_optional(&state.db)
        .await?;
        let (session_id, id, role, last_seen, private) = row.ok_or(AppError::Unauthorized)?;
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
        Ok(User { id, private: private && User::may_go_private(role), role, session_id })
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
