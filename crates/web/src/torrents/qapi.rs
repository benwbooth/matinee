//! Calls to qBittorrent's API through Matinee's owner-only pass-through
//! (`/api/qbit/<path>` = qBittorrent's `/api/v2/<path>`).

use crate::api::{ApiError, ApiResult};
use gloo_net::http::{Request, Response};
use serde_json::Value;

async fn check(resp: Result<Response, gloo_net::Error>) -> ApiResult<Response> {
    let resp = resp.map_err(|e| ApiError::Message(format!("Can't reach Matinee ({e}).")))?;
    match resp.status() {
        200..=299 => Ok(resp),
        401 => Err(ApiError::Unauthorized),
        _ => {
            let text = resp.text().await.unwrap_or_default();
            Err(ApiError::Message(if text.trim().is_empty() {
                format!("qBittorrent said no (HTTP {})", resp.status())
            } else {
                text.trim().to_owned()
            }))
        }
    }
}

pub fn enc(s: &str) -> String {
    js_sys::encode_uri_component(s).as_string().unwrap_or_default()
}

/// `GET` returning JSON.
pub async fn get(path: &str) -> ApiResult<Value> {
    let resp = check(Request::get(&format!("/api/qbit/{path}")).send().await).await?;
    let text = resp.text().await.map_err(|e| ApiError::Message(e.to_string()))?;
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).or(Ok(Value::String(text)))
}

/// `GET` returning plain text.
pub async fn get_text(path: &str) -> ApiResult<String> {
    let resp = check(Request::get(&format!("/api/qbit/{path}")).send().await).await?;
    resp.text().await.map_err(|e| ApiError::Message(e.to_string()))
}

/// `POST` a form; returns the reply text.
pub async fn post(path: &str, form: &[(&str, &str)]) -> ApiResult<String> {
    let body = form.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&");
    let req = Request::post(&format!("/api/qbit/{path}"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .map_err(|e| ApiError::Message(e.to_string()))?;
    let resp = check(req.send().await).await?;
    resp.text().await.map_err(|e| ApiError::Message(e.to_string()))
}

/// `POST` a form for torrents: `hashes` joined with `|`.
pub async fn act(path: &str, hashes: &[String], extra: &[(&str, &str)]) -> ApiResult<String> {
    let joined = hashes.join("|");
    let mut form = vec![("hashes", joined.as_str())];
    form.extend_from_slice(extra);
    post(path, &form).await
}

/// `POST` multipart (file uploads).
pub async fn post_multipart(path: &str, form: web_sys::FormData) -> ApiResult<String> {
    let req = Request::post(&format!("/api/qbit/{path}")).body(form).map_err(|e| ApiError::Message(e.to_string()))?;
    let resp = check(req.send().await).await?;
    resp.text().await.map_err(|e| ApiError::Message(e.to_string()))
}

pub async fn set_prefs(prefs: &Value) -> ApiResult<()> {
    post("app/setPreferences", &[("json", &prefs.to_string())]).await.map(drop)
}
