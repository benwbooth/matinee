//! Against a real, throwaway qBittorrent (skipped unless MATINEE_TEST_QBIT_URL
//! and MATINEE_TEST_QBIT_PASSWORD are set). Run it on an isolated Docker
//! network: the torrent added here has no trackers and is added stopped.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use common::*;
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;

fn bencode_torrent(name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"d4:infod6:lengthi1024e4:name");
    out.extend_from_slice(format!("{}:{}", name.len(), name).as_bytes());
    out.extend_from_slice(b"12:piece lengthi16384e6:pieces20:");
    out.extend_from_slice(&[7u8; 20]);
    out.extend_from_slice(b"ee");
    out
}

async fn raw(app: &App, cookie: &str, req: Request<Body>) -> (StatusCode, Vec<u8>) {
    let mut req = req;
    req.headers_mut().insert(header::COOKIE, cookie.parse().unwrap());
    let res = app.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    (status, res.into_body().collect().await.unwrap().to_bytes().to_vec())
}

#[tokio::test]
async fn pass_through_and_sync_against_real_qbittorrent() {
    let (Ok(url), Ok(password)) = (std::env::var("MATINEE_TEST_QBIT_URL"), std::env::var("MATINEE_TEST_QBIT_PASSWORD")) else {
        eprintln!("skipped: no test qBittorrent");
        return;
    };
    let app = app().await;
    let owner = setup_owner(&app).await;
    let (s, _, _) = app
        .call("PATCH", "/api/settings", Some(&owner), Some(json!({"qbit.url": url, "qbit.username": "admin", "qbit.password": password})))
        .await;
    assert_eq!(s, StatusCode::OK);

    // Reads pass through.
    let (s, body) = raw(&app, &owner, Request::get("/api/qbit/app/webapiVersion").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert!(String::from_utf8_lossy(&body).starts_with('2'));

    // A multipart add passes through unchanged.
    let name = format!("matinee-test-{}", std::process::id());
    let boundary = "matineeboundary";
    let mut form = Vec::new();
    form.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"torrents\"; filename=\"t.torrent\"\r\nContent-Type: application/x-bittorrent\r\n\r\n").as_bytes());
    form.extend_from_slice(&bencode_torrent(&name));
    form.extend_from_slice(format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"stopped\"\r\n\r\ntrue\r\n--{boundary}--\r\n").as_bytes());
    let (s, body) = raw(
        &app,
        &owner,
        Request::post("/api/qbit/torrents/add")
            .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
            .body(Body::from(form))
            .unwrap(),
    )
    .await;
    assert!(s.is_success(), "{s} {}", String::from_utf8_lossy(&body));

    // Matinee's own sync sees it.
    let mut hash = None;
    for _ in 0..50 {
        let data = app.state.qbit.get_json(&app.state, "sync/maindata", Some("rid=0")).await.unwrap();
        app.state.qbit.apply(&data);
        hash = app.state.qbit.with_snapshot(|s| {
            s.torrents.iter().find(|(_, t)| t.get("name").and_then(|n| n.as_str()) == Some(name.as_str())).map(|(h, _)| h.clone())
        });
        if hash.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let hash = hash.expect("the added torrent shows up in maindata");

    // The login can't be changed from the browser; other preferences can be read.
    let (s, _) = raw(
        &app,
        &owner,
        Request::post("/api/qbit/app/setPreferences")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("json=%7B%22web_ui_password%22%3A%22x%22%7D"))
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = raw(&app, &owner, Request::post("/api/qbit/auth/logout").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Kids never reach qBittorrent.
    app.call("POST", "/api/users", Some(&owner), Some(json!({"username": "kid", "display_name": "Kid", "role": "kid", "password": "kidpassword"}))).await;
    let (_, _, kid) = app.call("POST", "/api/login", None, Some(json!({"username": "kid", "password": "kidpassword"}))).await;
    let (s, _) = raw(&app, &kid.unwrap(), Request::get("/api/qbit/torrents/info").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Clean up through the pass-through too.
    let (s, _) = raw(
        &app,
        &owner,
        Request::post("/api/qbit/torrents/delete")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(format!("hashes={hash}&deleteFiles=true")))
            .unwrap(),
    )
    .await;
    assert!(s.is_success());
}
