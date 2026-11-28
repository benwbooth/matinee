//! Calls to the server's JSON API.

use gloo_net::http::{Request, Response};
use matinee_core::*;
use serde::{Serialize, de::DeserializeOwned};

#[derive(Debug, Clone)]
pub enum ApiError {
    /// Not signed in, or the session ended.
    Unauthorized,
    Message(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Unauthorized => write!(f, "Please sign in again."),
            ApiError::Message(m) => write!(f, "{m}"),
        }
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

thread_local! {
    /// The UI version the server named in its first reply since this page loaded.
    static UI_VERSION: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The server was upgraded while this page was open: load the new UI rather
/// than misread the new API. Returns true when a reload is under way.
fn reload_if_upgraded(resp: &Response) -> bool {
    let Some(version) = resp.headers().get("x-matinee-ui") else { return false };
    let upgraded = UI_VERSION.with(|v| {
        let mut v = v.borrow_mut();
        match v.as_deref() {
            None => {
                *v = Some(version);
                false
            }
            Some(old) => old != version,
        }
    });
    if upgraded && let Some(w) = web_sys::window() {
        let _ = w.location().reload();
    }
    upgraded
}

async fn check(resp: Result<Response, gloo_net::Error>) -> ApiResult<Response> {
    let resp = resp.map_err(|e| ApiError::Message(format!("Can't reach Matinee ({e}).")))?;
    if reload_if_upgraded(&resp) {
        return Err(ApiError::Message("Matinee was updated; reloading\u{2026}".into()));
    }
    match resp.status() {
        200..=299 => Ok(resp),
        401 => Err(ApiError::Unauthorized),
        429 => Err(ApiError::Message("Too many wrong tries. Wait a few minutes and try again.".into())),
        _ => {
            let text = resp.text().await.unwrap_or_default();
            Err(ApiError::Message(if text.is_empty() { format!("Error {}", resp.status()) } else { text }))
        }
    }
}

async fn json<T: DeserializeOwned>(resp: Response) -> ApiResult<T> {
    resp.json().await.map_err(|e| ApiError::Message(format!("Unexpected reply ({e}).")))
}

async fn get<T: DeserializeOwned>(url: &str) -> ApiResult<T> {
    json(check(Request::get(url).send().await).await?).await
}

async fn send<B: Serialize>(method: &str, url: &str, body: &B) -> ApiResult<Response> {
    let builder = match method {
        "PATCH" => Request::patch(url),
        "DELETE" => Request::delete(url),
        _ => Request::post(url),
    };
    let req = builder.json(body).map_err(|e| ApiError::Message(e.to_string()))?;
    check(req.send().await).await
}

pub async fn setup_state() -> ApiResult<SetupState> {
    get("/api/setup").await
}

pub async fn setup(req: &SetupRequest) -> ApiResult<Me> {
    json(send("POST", "/api/setup", req).await?).await
}

pub async fn login(req: &LoginRequest) -> ApiResult<Me> {
    json(send("POST", "/api/login", req).await?).await
}

pub async fn logout() -> ApiResult<()> {
    send("POST", "/api/logout", &()).await.map(drop)
}

pub async fn me() -> ApiResult<Me> {
    get("/api/me").await
}

pub async fn update_me(update: &UserUpdate) -> ApiResult<Me> {
    json(send("PATCH", "/api/me", update).await?).await
}

pub async fn change_password(change: &PasswordChange) -> ApiResult<()> {
    send("POST", "/api/me/password", change).await.map(drop)
}

pub async fn change_pin(pin: &str) -> ApiResult<()> {
    send("POST", "/api/me/pin", &PinChange { pin: pin.to_owned() }).await.map(drop)
}

pub async fn sessions() -> ApiResult<Vec<SessionRow>> {
    get("/api/me/sessions").await
}

pub async fn end_session(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/me/sessions/{id}"), &()).await.map(drop)
}

pub async fn profiles() -> ApiResult<Vec<Profile>> {
    get("/api/profiles").await
}

pub async fn switch(id: i64, secret: &str) -> ApiResult<Me> {
    json(send("POST", "/api/switch", &SwitchRequest { id, secret: secret.to_owned() }).await?).await
}

pub async fn users() -> ApiResult<Vec<UserRow>> {
    get("/api/users").await
}

pub async fn create_user(user: &NewUser) -> ApiResult<UserRow> {
    json(send("POST", "/api/users", user).await?).await
}

pub async fn update_user(id: i64, update: &UserUpdate) -> ApiResult<UserRow> {
    json(send("PATCH", &format!("/api/users/{id}"), update).await?).await
}

pub async fn delete_user(id: i64) -> ApiResult<()> {
    send("DELETE", &format!("/api/users/{id}"), &()).await.map(drop)
}
