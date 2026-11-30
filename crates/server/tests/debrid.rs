//! Premiumize downloads end to end, against a fake Premiumize.

mod common;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use common::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const CACHED: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const VIDEO: &[u8] = b"pretend this is a video file, long enough to resume halfway";

#[derive(Default)]
struct Fake {
    lists: usize,
    deleted: Vec<String>,
    base: String,
}

type S = Arc<Mutex<Fake>>;

async fn cache(Query(q): Query<Vec<(String, String)>>) -> Json<Value> {
    let answers: Vec<bool> = q.iter().filter(|(k, _)| k == "items[]").map(|(_, v)| v == CACHED).collect();
    Json(json!({"status": "success", "response": answers}))
}

async fn create() -> Json<Value> {
    Json(json!({"status": "success", "id": "t1", "name": "Some.Show.S01E01", "type": "torrent"}))
}

async fn list(State(s): State<S>) -> Json<Value> {
    let mut f = s.lock().unwrap();
    f.lists += 1;
    let t = if f.lists < 2 {
        json!({"id": "t1", "name": "Some.Show.S01E01", "status": "running", "progress": 0.4, "message": "Downloading"})
    } else {
        json!({"id": "t1", "name": "Some.Show.S01E01", "status": "finished", "progress": 1, "folder_id": "f1"})
    };
    Json(json!({"status": "success", "transfers": [t]}))
}

async fn folder(State(s): State<S>, Query(q): Query<HashMap<String, String>>) -> Json<Value> {
    let base = s.lock().unwrap().base.clone();
    let content = match q.get("id").map(String::as_str) {
        Some("f1") => json!([
            {"id": "i1", "name": "Some.Show.S01E01.mkv", "type": "file", "size": VIDEO.len(), "link": format!("{base}/dl/video")},
            {"id": "f2", "name": "Extras", "type": "folder"},
            {"id": "i2", "name": "setup.exe", "type": "file", "size": 4, "link": format!("{base}/dl/exe")},
        ]),
        Some("f2") => json!([{"id": "i3", "name": "info.nfo", "type": "file", "size": 3, "link": format!("{base}/dl/nfo")}]),
        _ => json!([]),
    };
    Json(json!({"status": "success", "content": content}))
}

async fn video(headers: HeaderMap) -> impl IntoResponse {
    // Honour Range like Premiumize's CDN.
    if let Some(start) = headers.get("range").and_then(|v| v.to_str().ok()).and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.trim_end_matches('-').parse::<usize>().ok()) {
        return (StatusCode::PARTIAL_CONTENT, VIDEO[start..].to_vec()).into_response();
    }
    VIDEO.to_vec().into_response()
}

async fn deleted(State(s): State<S>, Form(f): Form<HashMap<String, String>>) -> Json<Value> {
    s.lock().unwrap().deleted.push(f.get("id").cloned().unwrap_or_default());
    Json(json!({"status": "success"}))
}

#[tokio::test]
async fn premiumize_download_end_to_end() {
    let fake: S = Arc::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    fake.lock().unwrap().base = base.clone();
    let mock = Router::new()
        .route("/cache/check", get(cache))
        .route("/transfer/create", post(create))
        .route("/transfer/list", get(list))
        .route("/folder/list", get(folder))
        .route("/transfer/delete", post(deleted))
        .route("/folder/delete", post(deleted))
        .route("/dl/video", get(video))
        .route("/dl/exe", get(|| async { "MZ!!" }))
        .route("/dl/nfo", get(|| async { "nfo" }))
        .with_state(fake.clone());
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    // Safe: this test binary has only this test.
    unsafe {
        std::env::set_var("MATINEE_PREMIUMIZE_URL", &base);
        std::env::set_var("MATINEE_DEBRID_TICK_MS", "100");
    }

    let app = app().await;
    let owner = setup_owner(&app).await;
    let dir = tempfile::tempdir().unwrap();
    let (s, _, _) = app
        .call("PATCH", "/api/settings", Some(&owner), Some(json!({
            "premiumize.api_key": "test-key",
            "downloads.debrid_dir": dir.path().to_string_lossy(),
            "downloads.debrid_cleanup_minutes": 0,
            "qbit.url": "http://127.0.0.1:9",
        })))
        .await;
    assert_eq!(s, StatusCode::OK);
    matinee_server::debrid::Debrid::start(app.state.clone());

    // A cached release goes to Premiumize; an uncached one to qBittorrent.
    let (s, results, _) = app
        .call("POST", "/api/downloads/add", Some(&owner), Some(json!({
            "links": [format!("magnet:?xt=urn:btih:{CACHED}&dn=Some.Show.S01E01"), "magnet:?xt=urn:btih:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"],
            "route": "auto", "category": "tv",
        })))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(results[0]["route"], "premiumize");
    assert_eq!(results[0]["ok"], true, "{results}");
    assert_eq!(results[1]["route"], "qbittorrent");

    // Followed through the cloud to the drive.
    let mut last = Value::Null;
    for _ in 0..100 {
        let (_, listing, _) = app.call("GET", "/api/downloads", Some(&owner), None).await;
        last = listing["items"].as_array().unwrap().iter().find(|i| i["source"] == "premiumize").cloned().unwrap_or(Value::Null);
        if last["state"] == "Completed" && !fake.lock().unwrap().deleted.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(last["state"], "Completed", "{last}");
    let base_dir = dir.path().join("tv").join("Some.Show.S01E01");
    assert_eq!(std::fs::read(base_dir.join("Some.Show.S01E01.mkv")).unwrap(), VIDEO);
    assert_eq!(std::fs::read(base_dir.join("Extras/info.nfo")).unwrap(), b"nfo");
    assert!(!base_dir.join("setup.exe").exists(), "executables are filtered out");
    // The cloud copy was removed (transfer and folder).
    let deleted = fake.lock().unwrap().deleted.clone();
    assert!(deleted.contains(&"t1".to_owned()) && deleted.contains(&"f1".to_owned()), "{deleted:?}");
    let (_, history, _) = app.call("GET", "/api/history?kind=download.", Some(&owner), None).await;
    let kinds: Vec<&str> = history["events"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    for k in ["download.added", "download.filtered", "download.completed", "download.cloud_removed"] {
        assert!(kinds.contains(&k), "{k} missing from {kinds:?}");
    }
}
