//! Settings, tags, history, tasks, backups and access tokens end to end.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

async fn kid_cookie(app: &App, owner: &str) -> String {
    let (_, kid, _) = app
        .call("POST", "/api/users", Some(owner), Some(json!({"username": "kid", "display_name": "Kid", "role": "kid", "password": "kidpassword"})))
        .await;
    assert!(kid["id"].is_number());
    let (_, _, cookie) = app.call("POST", "/api/login", None, Some(json!({"username": "kid", "password": "kidpassword"}))).await;
    cookie.unwrap()
}

#[tokio::test]
async fn settings_validate_store_and_reset() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    let (s, list, _) = app.call("GET", "/api/settings", Some(&owner), None).await;
    assert_eq!(s, StatusCode::OK);
    let keep = list.as_array().unwrap().iter().find(|x| x["key"] == "backup.keep").unwrap();
    assert_eq!(keep["value"], 7);
    assert!(keep["help"].as_str().unwrap().len() > 10);

    let (s, _, _) = app.call("PATCH", "/api/settings", Some(&owner), Some(json!({"backup.keep": 500}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = app.call("PATCH", "/api/settings", Some(&owner), Some(json!({"nope": 1}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, list, _) =
        app.call("PATCH", "/api/settings", Some(&owner), Some(json!({"backup.keep": 3, "health.containers": "a\nb"}))).await;
    assert_eq!(s, StatusCode::OK);
    let get = |key: &str| list.as_array().unwrap().iter().find(|x| x["key"] == key).unwrap()["value"].clone();
    assert_eq!(get("backup.keep"), 3);
    assert_eq!(get("health.containers"), json!(["a", "b"]));
    assert_eq!(app.state.settings.number("backup.keep"), 3);

    // null goes back to the default
    let (_, list, _) = app.call("PATCH", "/api/settings", Some(&owner), Some(json!({"backup.keep": null}))).await;
    assert_eq!(list.as_array().unwrap().iter().find(|x| x["key"] == "backup.keep").unwrap()["value"], 7);

    // The change is in the history, and kids can't see or change settings.
    let (_, history, _) = app.call("GET", "/api/history?kind=settings.", Some(&owner), None).await;
    assert!(history["events"].as_array().unwrap().iter().any(|e| e["message"].as_str().unwrap().contains("Backups to keep")));
    let kid = kid_cookie(&app, &owner).await;
    let (s, _, _) = app.call("GET", "/api/settings", Some(&kid), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn tags_are_unique_and_owner_managed() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    let (s, tag, _) = app.call("POST", "/api/tags", Some(&owner), Some(json!({"name": "keep", "color": "#f2a93b"}))).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = app.call("POST", "/api/tags", Some(&owner), Some(json!({"name": "KEEP"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = app.call("POST", "/api/tags", Some(&owner), Some(json!({"name": "x", "color": "red"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let id = tag["id"].as_i64().unwrap();
    let (s, renamed, _) = app.call("PATCH", &format!("/api/tags/{id}"), Some(&owner), Some(json!({"name": "Keep forever"}))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(renamed["name"], "Keep forever");
    let kid = kid_cookie(&app, &owner).await;
    let (s, list, _) = app.call("GET", "/api/tags", Some(&kid), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (s, _, _) = app.call("DELETE", &format!("/api/tags/{id}"), Some(&kid), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _, _) = app.call("DELETE", &format!("/api/tags/{id}"), Some(&owner), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn history_records_sign_ins_and_filters() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    app.call("POST", "/api/login", None, Some(json!({"username": "ben", "password": "wrong"}))).await;
    app.call("POST", "/api/login", None, Some(json!({"username": "ben", "password": "longpassword", "device": "Firefox on Linux"}))).await;
    let (_, all, _) = app.call("GET", "/api/history", Some(&owner), None).await;
    let kinds: Vec<&str> = all["events"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["user.login", "user.login_failed", "user.created"]);
    assert_eq!(all["events"][0]["user_name"], "Ben");
    let (_, warnings, _) = app.call("GET", "/api/history?level=warning", Some(&owner), None).await;
    assert_eq!(warnings["events"].as_array().unwrap().len(), 1);
    let (_, page, _) = app.call("GET", "/api/history?limit=1", Some(&owner), None).await;
    assert_eq!(page["more"], true);
    let before = page["events"][0]["id"].as_i64().unwrap();
    let (_, next, _) = app.call("GET", &format!("/api/history?limit=5&before={before}"), Some(&owner), None).await;
    assert_eq!(next["events"].as_array().unwrap().len(), 2);
    let (_, found, _) = app.call("GET", "/api/history?q=Firefox", Some(&owner), None).await;
    assert_eq!(found["events"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn access_tokens_act_as_their_account() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    let (s, made, _) = app.call("POST", "/api/me/tokens", Some(&owner), Some(json!({"name": "Hearth"}))).await;
    assert_eq!(s, StatusCode::OK);
    let secret = made["secret"].as_str().unwrap().to_owned();
    assert!(secret.starts_with("mt_"));
    let bearer = |path: &str| {
        let app = &app.app;
        let secret = secret.clone();
        let path = path.to_owned();
        async move {
            use tower::ServiceExt;
            let req = axum::http::Request::get(path)
                .header("authorization", format!("Bearer {secret}"))
                .body(axum::body::Body::empty())
                .unwrap();
            app.clone().oneshot(req).await.unwrap().status()
        }
    };
    assert_eq!(bearer("/api/me").await, StatusCode::OK);
    assert_eq!(bearer("/api/health").await, StatusCode::OK);
    let (_, list, _) = app.call("GET", "/api/me/tokens", Some(&owner), None).await;
    assert_eq!(list[0]["name"], "Hearth");
    assert!(list[0].get("secret").is_none());
    let id = made["token"]["id"].as_i64().unwrap();
    app.call("DELETE", &format!("/api/me/tokens/{id}"), Some(&owner), None).await;
    assert_eq!(bearer("/api/me").await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn backups_create_list_validate_and_prune() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    let (s, made, _) = app.call("POST", "/api/backups", Some(&owner), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(made["kind"], "manual");
    assert!(made["size_bytes"].as_u64().unwrap() > 0);

    // Scheduled ones are pruned to the setting; manual ones stay.
    app.call("PATCH", "/api/settings", Some(&owner), Some(json!({"backup.keep": 1}))).await;
    for _ in 0..3 {
        matinee_server::backup::scheduled(&app.state).await.unwrap();
    }
    let (_, list, _) = app.call("GET", "/api/backups", Some(&owner), None).await;
    let kinds: Vec<&str> = list.as_array().unwrap().iter().map(|b| b["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds.iter().filter(|k| **k == "scheduled").count(), 1);
    assert_eq!(kinds.iter().filter(|k| **k == "manual").count(), 1);

    // Path tricks are refused; a non-database upload is rejected.
    let (s, _, _) = app.call("GET", "/api/backups/..%2Ft.db", Some(&owner), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _, _) = app.call("POST", "/api/backups/upload", Some(&owner), Some(json!({"not": "sqlite"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn restore_swaps_the_database_at_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("matinee.db");
    std::fs::create_dir_all(dir.path().join("backups")).unwrap();
    std::fs::write(&db, b"current").unwrap();
    std::fs::write(dir.path().join("backups/matinee-manual-20261130-101500.db"), b"older").unwrap();
    std::fs::write(dir.path().join("restore-pending"), "matinee-manual-20261130-101500.db").unwrap();
    matinee_server::backup::apply_pending_restore(dir.path(), &db).unwrap();
    assert_eq!(std::fs::read(&db).unwrap(), b"older");
    assert!(!dir.path().join("restore-pending").exists());
    let kept: Vec<_> = std::fs::read_dir(dir.path().join("backups"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("matinee-before-restore-"))
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read(kept[0].path()).unwrap(), b"current");
}

#[tokio::test]
async fn tasks_list_run_and_record() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    matinee_server::tasks::Scheduler::start(app.state.clone()).await.unwrap();
    let (s, tasks, _) = app.call("GET", "/api/tasks", Some(&owner), None).await;
    assert_eq!(s, StatusCode::OK);
    let names: Vec<&str> = tasks.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["health", "backup", "library_import", "library_scan", "speed", "space_guard", "indexer_definitions", "requests", "acquire_rss", "acquire_search", "acquire_queue", "title_refresh", "subtitles", "cleanup", "discover_warm", "stream_cleanup", "acquire_compare", "housekeeping"]);
    let (s, _, _) = app.call("POST", "/api/tasks/housekeeping/run", Some(&owner), None).await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let (s, _, _) = app.call("POST", "/api/tasks/nope/run", Some(&owner), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    for _ in 0..100 {
        let (_, tasks, _) = app.call("GET", "/api/tasks", Some(&owner), None).await;
        let hk = tasks.as_array().unwrap().iter().find(|t| t["name"] == "housekeeping").unwrap().clone();
        if hk["last_result"] == "ok" {
            assert!(hk["last_message"].as_str().unwrap().contains("Removed"));
            assert!(hk["next_run_at"].is_string());
            let saved: (String,) = sqlx::query_as("SELECT last_result FROM task_runs WHERE name = 'housekeeping'")
                .fetch_one(&app.state.db)
                .await
                .unwrap();
            assert_eq!(saved.0, "ok");
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("housekeeping never finished");
}

#[tokio::test]
async fn health_reports_a_missing_media_drive_as_an_error() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    app.call(
        "PATCH",
        "/api/settings",
        Some(&owner),
        Some(json!({"health.media_path": "/nonexistent-media", "health.containers": [], "vpn.status_dir": "/nonexistent-pia", "vpn.proxy_url": "http://127.0.0.1:9"})),
    )
    .await;
    matinee_server::health::run(&app.state).await.unwrap();
    let (s, report, _) = app.call("GET", "/api/health", Some(&owner), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(report["level"], "error");
    let check = |name: &str| report["checks"].as_array().unwrap().iter().find(|c| c["name"] == name).unwrap().clone();
    assert_eq!(check("database")["level"], "info");
    assert_eq!(check("media_mount")["level"], "error");
    assert_eq!(check("vpn")["level"], "error");
    assert_eq!(check("vpn_proxy")["level"], "error");
    let (_, summary, _) = app.call("GET", "/api/health/summary", None, None).await;
    assert_eq!(summary["level"], "error");
    assert!(summary["problems"].as_array().unwrap().iter().any(|p| p == "media_mount"));
    assert!(summary.get("checks").is_none());
    // Problems at startup are in the history.
    let (_, history, _) = app.call("GET", "/api/history?kind=health.", Some(&owner), None).await;
    assert!(history["events"].as_array().unwrap().len() >= 3);
}
