//! A throwaway server for the API tests.
#![allow(dead_code)]

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use matinee_server::{AppState, config::Config, open_db, router};
use serde_json::{Value, json};
use tower::ServiceExt;

pub struct App {
    pub app: axum::Router,
    pub state: AppState,
    _dir: tempfile::TempDir,
}

pub async fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("t.db").display());
    let config = Config { listen: String::new(), db_url: url.clone(), data_dir: dir.path().to_owned(), web_dir: None, ram_dir: dir.path().join("ram") };
    let pool = open_db(&url).await.unwrap();
    let state = AppState::new(pool, config, Default::default()).await.unwrap();
    App { app: router(state.clone()), state, _dir: dir }
}

impl App {
    /// Returns status, JSON body (or Null), and the session cookie if one was set.
    pub async fn call(&self, method: &str, path: &str, cookie: Option<&str>, body: Option<Value>) -> (StatusCode, Value, Option<String>) {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        let req = match body {
            Some(b) => req.header(header::CONTENT_TYPE, "application/json").body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let cookie = res
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.split(';').next().unwrap().to_owned());
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json, cookie)
    }
}

pub async fn setup_owner(app: &App) -> String {
    let (s, me, cookie) = app
        .call("POST", "/api/setup", None, Some(json!({"username": "ben", "display_name": "Ben", "password": "longpassword"})))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(me["role"], "owner");
    cookie.unwrap()
}

