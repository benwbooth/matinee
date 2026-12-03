//! Accounts API: first-run setup, sign-in, the profile picker, your own
//! account, and the owner's account management.

use crate::AppState;
use crate::auth::{self, Owner, User};
use crate::error::{AppError, AppResult, bad};
use crate::events::EventInput;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use chrono::Utc;
use matinee_core::*;
use sqlx::SqlitePool;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/setup", get(setup_state).post(setup))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/me", get(me).patch(update_me))
        .route("/api/me/password", post(change_password))
        .route("/api/me/pin", post(change_pin))
        .route("/api/me/private", post(set_private))
        .route("/api/me/sessions", get(my_sessions))
        .route("/api/me/sessions/{id}", delete(end_session))
        .route("/api/me/tokens", get(my_tokens).post(create_token))
        .route("/api/me/tokens/{id}", delete(revoke_token))
        .route("/api/profiles", get(profiles))
        .route("/api/switch", post(switch))
        .route("/api/users", get(list_users).post(create_user))
        .route("/api/users/{id}", patch(update_user).delete(delete_user))
}

#[derive(sqlx::FromRow)]
struct UserRecord {
    id: i64,
    username: String,
    display_name: String,
    role: String,
    avatar: String,
    password_hash: Option<String>,
    pin_hash: Option<String>,
    disabled: bool,
    created_at: String,
    last_seen: Option<String>,
    subtitles: String,
    subtitle_language: String,
}

impl UserRecord {
    fn role(&self) -> Role {
        Role::parse(&self.role).unwrap_or(Role::Guest)
    }

    fn me(&self) -> Me {
        Me {
            id: self.id,
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            role: self.role(),
            avatar: self.avatar.clone(),
            has_pin: self.pin_hash.is_some(),
            private: false,
            subtitles: self.subtitles.clone(),
            subtitle_language: self.subtitle_language.clone(),
        }
    }

    fn row(&self) -> UserRow {
        UserRow {
            id: self.id,
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            role: self.role(),
            avatar: self.avatar.clone(),
            has_password: self.password_hash.is_some(),
            has_pin: self.pin_hash.is_some(),
            disabled: self.disabled,
            created_at: self.created_at.clone(),
            last_seen: self.last_seen.clone(),
        }
    }

    /// Switching to this profile from the picker asks for a secret.
    fn locked(&self) -> bool {
        self.role().needs_pin_to_switch() || self.pin_hash.is_some()
    }
}

const USER_COLUMNS: &str =
    "id, username, display_name, role, avatar, password_hash, pin_hash, disabled, created_at, last_seen, subtitles, subtitle_language";

async fn user_by_id(db: &SqlitePool, id: i64) -> AppResult<UserRecord> {
    sqlx::query_as(&format!("SELECT {USER_COLUMNS} FROM users WHERE id = ?"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

async fn all_users(db: &SqlitePool) -> AppResult<Vec<UserRecord>> {
    Ok(sqlx::query_as(&format!("SELECT {USER_COLUMNS} FROM users ORDER BY role = 'kid', role = 'guest', display_name"))
        .fetch_all(db)
        .await?)
}

async fn user_count(db: &SqlitePool) -> AppResult<i64> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM users").fetch_one(db).await?)
}

/// Owners still able to sign in, other than `except`.
async fn other_active_owners(db: &SqlitePool, except: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role = 'owner' AND disabled = 0 AND id != ?")
        .bind(except)
        .fetch_one(db)
        .await?)
}

fn check_password(password: &str) -> AppResult<()> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(bad(format!("Use at least {MIN_PASSWORD_CHARS} characters for the password.")));
    }
    Ok(())
}

fn check_pin(pin: &str) -> AppResult<()> {
    if !valid_pin(pin) {
        return Err(bad("A PIN is 4 to 6 digits."));
    }
    Ok(())
}

fn check_display_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(bad("Give the profile a name (up to 40 characters)."));
    }
    Ok(name.to_owned())
}

fn check_avatar(avatar: &str) -> AppResult<String> {
    if avatar.is_empty() {
        return Ok(AVATARS[0].to_owned());
    }
    if !AVATARS.contains(&avatar) {
        return Err(bad("Unknown avatar."));
    }
    Ok(avatar.to_owned())
}

/// Owners and adults sign in with a password.
fn check_role_secrets(role: Role, has_password: bool) -> AppResult<()> {
    if role.needs_pin_to_switch() && !has_password {
        return Err(bad(format!("{} accounts need a password.", role.label())));
    }
    Ok(())
}

/// A new session for `user_id` on this device, as a response carrying its cookie.
async fn start_session(state: &AppState, headers: &HeaderMap, user_id: i64, device: &str) -> AppResult<Response> {
    let token = auth::new_token();
    let now = Utc::now();
    let device: String = device.trim().chars().take(80).collect();
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, device, created_at, last_seen, expires_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(auth::hash_token(&token))
    .bind(user_id)
    .bind(device)
    .bind(now.to_rfc3339())
    .bind(now.to_rfc3339())
    .bind((now + auth::SESSION_LIFETIME).to_rfc3339())
    .execute(&state.db)
    .await?;
    let user = user_by_id(&state.db, user_id).await?;
    Ok(([(header::SET_COOKIE, auth::session_cookie(&token, auth::is_https(headers)))], Json(user.me())).into_response())
}

async fn setup_state(State(state): State<AppState>) -> AppResult<Json<SetupState>> {
    Ok(Json(SetupState { needs_setup: user_count(&state.db).await? == 0 }))
}

async fn setup(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<SetupRequest>) -> AppResult<Response> {
    let username = req.username.trim().to_lowercase();
    if !valid_username(&username) {
        return Err(bad("User names use lowercase letters, digits, '.', '-' and '_'."));
    }
    let display_name = check_display_name(&req.display_name)?;
    check_password(&req.password)?;
    let hash = auth::hash_secret_blocking(req.password).await?;
    // Only while there are no accounts at all: the check and the insert are one statement,
    // so two first-run tabs can't both make an owner.
    let inserted = sqlx::query(
        "INSERT INTO users (username, display_name, role, password_hash, created_at)
         SELECT ?, ?, 'owner', ?, ? WHERE NOT EXISTS (SELECT 1 FROM users)",
    )
    .bind(&username)
    .bind(&display_name)
    .bind(hash)
    .bind(Utc::now().to_rfc3339())
    .execute(&state.db)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(AppError::Forbidden);
    }
    let id = inserted.last_insert_rowid();
    state
        .events
        .emit(EventInput::new("user.created", Level::Info, "accounts", format!("Set up Matinee with owner account {username}")).by(id))
        .await;
    start_session(&state, &headers, id, "").await
}

async fn login(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<LoginRequest>) -> AppResult<Response> {
    let username = req.username.trim().to_lowercase();
    let key = format!("login:{username}");
    state.throttle.check(&key)?;
    let user: Option<UserRecord> =
        sqlx::query_as(&format!("SELECT {USER_COLUMNS} FROM users WHERE username = ? AND disabled = 0"))
            .bind(&username)
            .fetch_optional(&state.db)
            .await?;
    let ok = match user.as_ref().and_then(|u| u.password_hash.clone()) {
        Some(hash) => auth::verify_secret_blocking(hash, req.password).await,
        None => false,
    };
    match (ok, user) {
        (true, Some(user)) => {
            state.throttle.clear(&key);
            let device = if req.device.trim().is_empty() { "an unknown device".to_owned() } else { req.device.trim().to_owned() };
            state
                .events
                .emit(EventInput::new("user.login", Level::Info, "accounts", format!("{} signed in on {device}", user.display_name)).by(user.id))
                .await;
            start_session(&state, &headers, user.id, &req.device).await
        }
        (_, user) => {
            state.throttle.fail(&key);
            let message = match &user {
                Some(u) => format!("Wrong password for {}", u.display_name),
                None => format!("Sign-in attempt for unknown user name {username:?}"),
            };
            let mut event = EventInput::new("user.login_failed", Level::Warning, "accounts", message);
            if let Some(u) = &user {
                event = event.by(u.id);
            }
            state.events.emit(event).await;
            Err(bad("That user name and password don't match."))
        }
    }
}

async fn logout(State(state): State<AppState>, user: Result<User, AppError>) -> AppResult<Response> {
    if let Ok(user) = user {
        sqlx::query("DELETE FROM sessions WHERE id = ?").bind(user.session_id).execute(&state.db).await?;
    }
    Ok(([(header::SET_COOKIE, auth::clear_cookie())], StatusCode::NO_CONTENT).into_response())
}

async fn me(State(state): State<AppState>, user: User) -> AppResult<Json<Me>> {
    let mut me = user_by_id(&state.db, user.id).await?.me();
    me.private = user.private;
    Ok(Json(me))
}

/// Private mode for this device: while on, nothing watched is recorded.
/// Kids and guests are always tracked, so they can't turn it on.
async fn set_private(State(state): State<AppState>, user: User, Json(req): Json<PrivateMode>) -> AppResult<Json<Me>> {
    if req.on && !User::may_go_private(user.role) {
        return Err(AppError::Forbidden);
    }
    if user.session_id == 0 {
        return Err(bad("Private mode is for a signed-in device, not an access token."));
    }
    sqlx::query("UPDATE sessions SET private = ? WHERE id = ?").bind(req.on).bind(user.session_id).execute(&state.db).await?;
    me(State(state), User { private: req.on && User::may_go_private(user.role), ..user }).await
}

/// Your own name and avatar (nothing else: role and secrets have their own rules).
async fn update_me(State(state): State<AppState>, user: User, Json(req): Json<UserUpdate>) -> AppResult<Json<Me>> {
    if let Some(name) = req.display_name {
        sqlx::query("UPDATE users SET display_name = ? WHERE id = ?")
            .bind(check_display_name(&name)?)
            .bind(user.id)
            .execute(&state.db)
            .await?;
    }
    if let Some(avatar) = req.avatar {
        sqlx::query("UPDATE users SET avatar = ? WHERE id = ?")
            .bind(check_avatar(&avatar)?)
            .bind(user.id)
            .execute(&state.db)
            .await?;
    }
    // Subtitles by default: anyone sets their own (kids too).
    if let Some(mode) = req.subtitles {
        if mode != "off" && mode != "on" {
            return Err(crate::error::bad("Subtitles are \"off\" or \"on\"."));
        }
        sqlx::query("UPDATE users SET subtitles = ? WHERE id = ?").bind(mode).bind(user.id).execute(&state.db).await?;
    }
    if let Some(lang) = req.subtitle_language {
        let lang = lang.trim().to_lowercase();
        if lang.len() > 8 || !lang.chars().all(|c| c.is_ascii_alphabetic() || c == '-') {
            return Err(crate::error::bad("That isn't a language code."));
        }
        sqlx::query("UPDATE users SET subtitle_language = ? WHERE id = ?").bind(lang).bind(user.id).execute(&state.db).await?;
    }
    me(State(state), user).await
}

async fn change_password(
    State(state): State<AppState>,
    user: User,
    Json(req): Json<PasswordChange>,
) -> AppResult<StatusCode> {
    if matches!(user.role, Role::Kid | Role::Guest) {
        // Their passwords are the owner's to set.
        return Err(AppError::Forbidden);
    }
    let record = user_by_id(&state.db, user.id).await?;
    let key = format!("password:{}", user.id);
    state.throttle.check(&key)?;
    if let Some(hash) = record.password_hash
        && !auth::verify_secret_blocking(hash, req.current).await
    {
        state.throttle.fail(&key);
        return Err(bad("The current password isn't right."));
    }
    state.throttle.clear(&key);
    check_password(&req.new)?;
    let hash = auth::hash_secret_blocking(req.new).await?;
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?").bind(hash).bind(user.id).execute(&state.db).await?;
    state
        .events
        .emit(EventInput::new("user.password_changed", Level::Info, "accounts", format!("{} changed their password", record.display_name)).by(user.id))
        .await;
    // Other devices signed in to this account have to sign in again.
    sqlx::query("DELETE FROM sessions WHERE user_id = ? AND id != ?")
        .bind(user.id)
        .bind(user.session_id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn change_pin(State(state): State<AppState>, user: User, Json(req): Json<PinChange>) -> AppResult<StatusCode> {
    if matches!(user.role, Role::Kid | Role::Guest) {
        return Err(AppError::Forbidden);
    }
    let hash = if req.pin.is_empty() {
        None
    } else {
        check_pin(&req.pin)?;
        Some(auth::hash_secret_blocking(req.pin).await?)
    };
    sqlx::query("UPDATE users SET pin_hash = ? WHERE id = ?").bind(hash).bind(user.id).execute(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn my_sessions(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<SessionRow>>> {
    let rows: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT id, device, created_at, last_seen FROM sessions WHERE user_id = ? AND expires_at > ? ORDER BY last_seen DESC",
    )
    .bind(user.id)
    .bind(Utc::now().to_rfc3339())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, device, created_at, last_seen)| SessionRow {
                id,
                device,
                created_at,
                last_seen,
                current: id == user.session_id,
            })
            .collect(),
    ))
}

async fn end_session(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let done = sqlx::query("DELETE FROM sessions WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    if done.rows_affected() == 0 { Err(AppError::NotFound) } else { Ok(StatusCode::NO_CONTENT) }
}

/// Every profile that can be switched to on this device (locked ones ask for
/// a PIN when picked).
async fn profiles(State(state): State<AppState>, _user: User) -> AppResult<Json<Vec<Profile>>> {
    Ok(Json(
        all_users(&state.db)
            .await?
            .into_iter()
            .filter(|u| !u.disabled)
            .map(|u| Profile {
                id: u.id,
                display_name: u.display_name.clone(),
                role: u.role(),
                avatar: u.avatar.clone(),
                locked: u.locked(),
            })
            .collect(),
    ))
}

/// Change the profile this device is signed in as. Owner and adult profiles,
/// and any with a PIN, ask for the PIN (or the password when there's no PIN).
async fn switch(State(state): State<AppState>, user: User, Json(req): Json<SwitchRequest>) -> AppResult<Json<Me>> {
    if user.session_id == 0 {
        return Err(bad("Access tokens can't switch profiles."));
    }
    let target = user_by_id(&state.db, req.id).await?;
    if target.disabled {
        return Err(AppError::NotFound);
    }
    if target.id != user.id && target.locked() {
        let key = format!("switch:{}", user.session_id);
        state.throttle.check(&key)?;
        let hash = target.pin_hash.clone().or(target.password_hash.clone());
        let ok = match hash {
            Some(hash) => auth::verify_secret_blocking(hash, req.secret).await,
            None => false,
        };
        if !ok {
            state.throttle.fail(&key);
            state
                .events
                .emit(EventInput::new("user.pin_failed", Level::Warning, "accounts", format!("Wrong PIN for {}", target.display_name)).by(target.id))
                .await;
            return Err(bad("That PIN isn't right."));
        }
        state.throttle.clear(&key);
    }
    // A new profile on this device starts tracked: private mode was the last person's.
    sqlx::query("UPDATE sessions SET user_id = ?, private = 0 WHERE id = ?")
        .bind(target.id)
        .bind(user.session_id)
        .execute(&state.db)
        .await?;
    Ok(Json(target.me()))
}

async fn list_users(State(state): State<AppState>, _owner: Owner) -> AppResult<Json<Vec<UserRow>>> {
    Ok(Json(all_users(&state.db).await?.iter().map(UserRecord::row).collect()))
}

async fn create_user(State(state): State<AppState>, Owner(owner): Owner, Json(req): Json<NewUser>) -> AppResult<Json<UserRow>> {
    let username = req.username.trim().to_lowercase();
    if !valid_username(&username) {
        return Err(bad("User names use lowercase letters, digits, '.', '-' and '_'."));
    }
    let display_name = check_display_name(&req.display_name)?;
    let avatar = check_avatar(&req.avatar)?;
    check_role_secrets(req.role, !req.password.is_empty())?;
    let password = if req.password.is_empty() {
        None
    } else {
        check_password(&req.password)?;
        Some(auth::hash_secret_blocking(req.password).await?)
    };
    let pin = if req.pin.is_empty() {
        None
    } else {
        check_pin(&req.pin)?;
        Some(auth::hash_secret_blocking(req.pin).await?)
    };
    let inserted = sqlx::query(
        "INSERT INTO users (username, display_name, role, avatar, password_hash, pin_hash, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT (username) DO NOTHING",
    )
    .bind(&username)
    .bind(display_name)
    .bind(req.role.as_str())
    .bind(avatar)
    .bind(password)
    .bind(pin)
    .bind(Utc::now().to_rfc3339())
    .execute(&state.db)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(bad(format!("There's already an account called {username}.")));
    }
    let row = user_by_id(&state.db, inserted.last_insert_rowid()).await?.row();
    state
        .events
        .emit(EventInput::new("user.created", Level::Info, "accounts", format!("Added {} ({})", row.display_name, row.role.label())).by(owner.id))
        .await;
    Ok(Json(row))
}

async fn update_user(
    State(state): State<AppState>,
    Owner(owner): Owner,
    Path(id): Path<i64>,
    Json(req): Json<UserUpdate>,
) -> AppResult<Json<UserRow>> {
    let user = user_by_id(&state.db, id).await?;
    let new_role = req.role.unwrap_or(user.role());
    let disabling = req.disabled == Some(true);
    if user.role() == Role::Owner
        && (new_role != Role::Owner || disabling)
        && other_active_owners(&state.db, id).await? == 0
    {
        return Err(bad("Keep at least one owner account that can sign in."));
    }
    let password = match req.password.as_deref() {
        None => user.password_hash.clone(),
        Some("") => None,
        Some(p) => {
            check_password(p)?;
            Some(auth::hash_secret_blocking(p.to_owned()).await?)
        }
    };
    check_role_secrets(new_role, password.is_some())?;
    let pin = match req.pin.as_deref() {
        None => user.pin_hash.clone(),
        Some("") => None,
        Some(p) => {
            check_pin(p)?;
            Some(auth::hash_secret_blocking(p.to_owned()).await?)
        }
    };
    let display_name = match &req.display_name {
        Some(n) => check_display_name(n)?,
        None => user.display_name.clone(),
    };
    let avatar = match &req.avatar {
        Some(a) => check_avatar(a)?,
        None => user.avatar.clone(),
    };
    let disabled = req.disabled.unwrap_or(user.disabled);
    sqlx::query(
        "UPDATE users SET display_name = ?, role = ?, avatar = ?, password_hash = ?, pin_hash = ?, disabled = ? WHERE id = ?",
    )
    .bind(display_name)
    .bind(new_role.as_str())
    .bind(avatar)
    .bind(&password)
    .bind(pin)
    .bind(disabled)
    .bind(id)
    .execute(&state.db)
    .await?;
    // A new password or a disabled account signs its devices out (not the owner's own one).
    if disabling || (req.password.is_some() && password != user.password_hash) {
        sqlx::query("DELETE FROM sessions WHERE user_id = ? AND id != ?")
            .bind(id)
            .bind(owner.session_id)
            .execute(&state.db)
            .await?;
    }
    let row = user_by_id(&state.db, id).await?.row();
    let mut changes = Vec::new();
    if row.role != user.role() {
        changes.push(format!("role {}", row.role.label()));
    }
    if req.password.is_some() {
        changes.push("password".to_owned());
    }
    if req.pin.is_some() {
        changes.push("PIN".to_owned());
    }
    if row.disabled != user.disabled {
        changes.push(if row.disabled { "disabled" } else { "enabled" }.to_owned());
    }
    if row.display_name != user.display_name || row.avatar != user.avatar {
        changes.push("name or picture".to_owned());
    }
    if !changes.is_empty() {
        state
            .events
            .emit(EventInput::new("user.changed", Level::Info, "accounts", format!("Changed {}: {}", row.display_name, changes.join(", "))).by(owner.id))
            .await;
    }
    Ok(Json(row))
}

async fn delete_user(State(state): State<AppState>, Owner(owner): Owner, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let user = user_by_id(&state.db, id).await?;
    if id == owner.id {
        return Err(bad("You can't delete the account you're using."));
    }
    if user.role() == Role::Owner && other_active_owners(&state.db, id).await? == 0 {
        return Err(bad("Keep at least one owner account that can sign in."));
    }
    sqlx::query("DELETE FROM users WHERE id = ?").bind(id).execute(&state.db).await?;
    state
        .events
        .emit(EventInput::new("user.deleted", Level::Info, "accounts", format!("Deleted {}'s account", user.display_name)).by(owner.id))
        .await;
    Ok(StatusCode::NO_CONTENT)
}

/// For the `reset-password` command: set a user's password from the server's terminal.
pub async fn reset_password(db: &SqlitePool, username: &str, password: &str) -> anyhow::Result<()> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        anyhow::bail!("use at least {MIN_PASSWORD_CHARS} characters");
    }
    let hash = auth::hash_secret(password)?;
    let done = sqlx::query("UPDATE users SET password_hash = ?, disabled = 0 WHERE username = ?")
        .bind(hash)
        .bind(username)
        .execute(db)
        .await?;
    if done.rows_affected() == 0 {
        anyhow::bail!("no account called {username}");
    }
    sqlx::query("DELETE FROM sessions WHERE user_id = (SELECT id FROM users WHERE username = ?)")
        .bind(username)
        .execute(db)
        .await?;
    Ok(())
}

async fn my_tokens(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<AccessToken>>> {
    let rows: Vec<(i64, String, String, Option<String>)> =
        sqlx::query_as("SELECT id, name, created_at, last_used FROM api_tokens WHERE user_id = ? ORDER BY created_at DESC")
            .bind(user.id)
            .fetch_all(&state.db)
            .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, name, created_at, last_used)| AccessToken { id, name, created_at, last_used })
            .collect(),
    ))
}

/// A token for a script or widget (Hearth, the updater's health check). It
/// acts as this account; the secret is shown only in this reply.
async fn create_token(
    State(state): State<AppState>,
    user: User,
    Json(req): Json<NewAccessToken>,
) -> AppResult<Json<CreatedToken>> {
    if matches!(user.role, Role::Kid | Role::Guest) {
        return Err(AppError::Forbidden);
    }
    if user.session_id == 0 {
        return Err(bad("Sign in to make access tokens."));
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(bad("Name the token after what will use it (up to 60 characters)."));
    }
    let secret = format!("{}{}", auth::TOKEN_PREFIX, auth::new_token());
    let now = Utc::now().to_rfc3339();
    let id = sqlx::query("INSERT INTO api_tokens (user_id, name, token_hash, created_at) VALUES (?, ?, ?, ?)")
        .bind(user.id)
        .bind(name)
        .bind(auth::hash_token(&secret))
        .bind(&now)
        .execute(&state.db)
        .await?
        .last_insert_rowid();
    state
        .events
        .emit(EventInput::new("token.created", Level::Info, "accounts", format!("Made access token \"{name}\"")).by(user.id))
        .await;
    Ok(Json(CreatedToken { token: AccessToken { id, name: name.to_owned(), created_at: now, last_used: None }, secret }))
}

async fn revoke_token(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let name: Option<String> = sqlx::query_scalar("DELETE FROM api_tokens WHERE id = ? AND user_id = ? RETURNING name")
        .bind(id)
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?;
    let name = name.ok_or(AppError::NotFound)?;
    state
        .events
        .emit(EventInput::new("token.revoked", Level::Info, "accounts", format!("Revoked access token \"{name}\"")).by(user.id))
        .await;
    Ok(StatusCode::NO_CONTENT)
}
