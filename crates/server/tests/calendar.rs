//! The calendar and its private feeds.

mod common;

use chrono::{TimeDelta, Utc};
use common::*;
use serde_json::json;

#[tokio::test]
async fn calendar_and_feeds() {
    let app = app().await;
    let state = &app.state;
    let owner = setup_owner(&app).await;
    let soon = Utc::now() + TimeDelta::days(2);
    let show: i64 = sqlx::query_scalar("INSERT INTO titles (kind, title, sort_title, monitored, runtime, added_at, updated_at, source, source_id) VALUES ('series', 'A Show', 'a show', 1, 45, '2026', '2026', 't', 1) RETURNING id").fetch_one(&state.db).await.unwrap();
    sqlx::query("INSERT INTO episodes (title_id, season, number, name, air_date, air_date_utc, monitored, source_id) VALUES (?, 1, 3, 'Third', ?, ?, 1, 1)")
        .bind(show)
        .bind(soon.format("%Y-%m-%d").to_string())
        .bind(soon.to_rfc3339())
        .execute(&state.db)
        .await
        .unwrap();
    let ufc: i64 = sqlx::query_scalar("INSERT INTO titles (kind, title, sort_title, monitored, added_at, updated_at, source, source_id) VALUES ('sports', 'UFC', 'ufc', 1, '2026', '2026', 't', 2) RETURNING id").fetch_one(&state.db).await.unwrap();
    let started = Utc::now() - TimeDelta::minutes(30);
    sqlx::query("INSERT INTO episodes (title_id, season, number, name, air_date, air_date_utc, monitored, monitored_parts, source_id) VALUES (?, 2026, 58, 'UFC 335', ?, ?, 1, 'Main Card', 2)")
        .bind(ufc)
        .bind(started.format("%Y-%m-%d").to_string())
        .bind(started.to_rfc3339())
        .execute(&state.db)
        .await
        .unwrap();
    let digital = (Utc::now() + TimeDelta::days(5)).format("%Y-%m-%d").to_string();
    sqlx::query("INSERT INTO titles (kind, title, sort_title, monitored, release_digital, added_at, updated_at, source, source_id) VALUES ('movie', 'A Movie', 'a movie', 1, ?, '2026', '2026', 't', 3)").bind(&digital).execute(&state.db).await.unwrap();

    let (s, list, _) = app.call("GET", "/api/calendar", Some(&owner), None).await;
    assert_eq!(s, 200, "{list}");
    let kinds: Vec<&str> = list.as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["sports", "episode", "digital"], "{list}");
    assert_eq!(list[0]["live"], json!(true));
    assert_eq!(list[0]["subtitle"], json!("UFC 335 · Main Card"));
    assert_eq!(list[1]["subtitle"], json!("S01E03 · Third"));
    assert_eq!(list[1]["status"], json!("upcoming"));

    // The private feed: works without signing in, stops when replaced.
    let (s, f, _) = app.call("POST", "/api/calendar/feed", Some(&owner), None).await;
    assert_eq!(s, 200);
    let ics = f["ics"].as_str().unwrap();
    let path = &ics[ics.find("/feed/").unwrap()..];
    let res = app.app.clone();
    let get = |p: String| {
        let r = res.clone();
        async move {
            use tower::ServiceExt;
            let resp = r.oneshot(axum::http::Request::get(p).body(axum::body::Body::empty()).unwrap()).await.unwrap();
            let status = resp.status();
            let body = http_body_util::BodyExt::collect(resp.into_body()).await.unwrap().to_bytes();
            (status, String::from_utf8_lossy(&body).into_owned())
        }
    };
    let (s, body) = get(path.to_owned()).await;
    assert_eq!(s, 200);
    assert!(body.starts_with("BEGIN:VCALENDAR") && body.contains("SUMMARY:A Show · S01E03 · Third"), "{body}");
    let (s, body) = get(path.replace(".ics", ".json")).await;
    assert_eq!(s, 200);
    assert!(body.contains("\"A Movie\""));
    app.call("POST", "/api/calendar/feed", Some(&owner), None).await;
    assert_eq!(get(path.to_owned()).await.0, 404, "the old address stops working");

    // A kid sees only what's approved.
    let (s, kid, _) = app.call("POST", "/api/users", Some(&owner), Some(json!({"username": "kid", "display_name": "Kid", "role": "kid"}))).await;
    assert_eq!(s, 200, "{kid}");
    let (s, _, _) = app.call("POST", "/api/switch", Some(&owner), Some(json!({"id": kid["id"]}))).await;
    assert_eq!(s, 200);
    let kid = Some(owner.clone());
    let (s, list, _) = app.call("GET", "/api/calendar", kid.as_deref(), None).await;
    assert_eq!(s, 200, "{list}");
    assert_eq!(list, json!([]));
}
