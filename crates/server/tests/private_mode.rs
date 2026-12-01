//! Private mode: an adult's viewing leaves no trace; kids are always tracked.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{Value, json};

async fn count(app: &App, sql: &str, user: i64) -> i64 {
    sqlx::query_scalar(sql).bind(user).fetch_one(&app.state.db).await.unwrap()
}

async fn traces(app: &App, user: i64) -> (i64, i64, i64) {
    (
        count(app, "SELECT COUNT(*) FROM watch_state WHERE user_id = ?", user).await,
        count(app, "SELECT COUNT(*) FROM plays WHERE user_id = ?", user).await,
        count(app, "SELECT COUNT(*) FROM events WHERE user_id = ?", user).await,
    )
}

async fn sign_in(app: &App, owner: &str, username: &str, role: &str) -> (String, i64) {
    let (s, u, _) = app
        .call("POST", "/api/users", Some(owner), Some(json!({"username": username, "display_name": username, "role": role, "password": "longpassword"})))
        .await;
    assert_eq!(s, StatusCode::OK, "{u}");
    let (s, _, cookie) = app.call("POST", "/api/login", None, Some(json!({"username": username, "password": "longpassword"}))).await;
    assert_eq!(s, StatusCode::OK);
    (cookie.unwrap(), u["id"].as_i64().unwrap())
}

fn continue_row(home: &Value) -> bool {
    home.as_array().into_iter().flatten().any(|r| r["key"] == "continue")
}

#[tokio::test]
async fn private_mode_leaves_no_trace_and_kids_cant_use_it() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    let file: i64 = sqlx::query_scalar(
        "INSERT INTO titles (kind, title, sort_title, added_at, updated_at, source, source_id) VALUES ('movie', 'A Film', 'a film', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', 'radarr', 1);
         INSERT INTO media_files (title_id, path, added_at) VALUES (last_insert_rowid(), '/nowhere/a.mkv', '2026-01-01T00:00:00Z') RETURNING id",
    )
    .fetch_one(&app.state.db)
    .await
    .unwrap();
    let watch = |pos: f64| json!({"file_id": file, "position": pos, "duration": 1000.0});

    let (mom, mom_id) = sign_in(&app, &owner, "mom", "adult").await;
    let (s, me, _) = app.call("POST", "/api/me/private", Some(&mom), Some(json!({"on": true}))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(me["private"], true);
    let (_, me, _) = app.call("GET", "/api/me", Some(&mom), None).await;
    assert_eq!(me["private"], true, "stays on for this device");
    let before = traces(&app, mom_id).await;

    // Half way, then to the end: playback reports are accepted but nothing is kept.
    for pos in [500.0, 1000.0] {
        let (s, _, _) = app.call("POST", "/api/progress", Some(&mom), Some(watch(pos))).await;
        assert_eq!(s, StatusCode::NO_CONTENT);
    }
    assert_eq!(traces(&app, mom_id).await, before, "no watch_state, plays or events");
    let (_, home, _) = app.call("GET", "/api/library/home", Some(&mom), None).await;
    assert!(!continue_row(&home), "nothing in Continue watching");

    // Off again: tracked exactly as before.
    let (_, me, _) = app.call("POST", "/api/me/private", Some(&mom), Some(json!({"on": false}))).await;
    assert_eq!(me["private"], false);
    app.call("POST", "/api/progress", Some(&mom), Some(watch(500.0))).await;
    let (ws, plays, _) = traces(&app, mom_id).await;
    assert_eq!((ws, plays), (1, 1));
    let (_, home, _) = app.call("GET", "/api/library/home", Some(&mom), None).await;
    assert!(continue_row(&home), "Continue watching is back");

    // Kids can't switch it on, and the server tracks them even if the flag is set.
    let (kid, kid_id) = sign_in(&app, &owner, "ryan", "kid").await;
    let (s, _, _) = app.call("POST", "/api/me/private", Some(&kid), Some(json!({"on": true}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    sqlx::query("UPDATE sessions SET private = 1 WHERE user_id = ?").bind(kid_id).execute(&app.state.db).await.unwrap();
    let (_, me, _) = app.call("GET", "/api/me", Some(&kid), None).await;
    assert_eq!(me["private"], false);
    app.call("POST", "/api/progress", Some(&kid), Some(watch(500.0))).await;
    let (ws, plays, _) = traces(&app, kid_id).await;
    assert_eq!((ws, plays), (1, 1), "kids are always tracked");

    // Guests can't either.
    let (guest, _) = sign_in(&app, &owner, "visitor", "guest").await;
    let (s, _, _) = app.call("POST", "/api/me/private", Some(&guest), Some(json!({"on": true}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Switching profile on a private device starts the next person tracked.
    let (_, me, _) = app.call("POST", "/api/me/private", Some(&owner), Some(json!({"on": true}))).await;
    assert_eq!(me["private"], true);
    let (s, me, _) = app.call("POST", "/api/switch", Some(&owner), Some(json!({"id": mom_id, "secret": "longpassword"}))).await;
    assert_eq!(s, StatusCode::OK, "{me}");
    let (_, me, _) = app.call("GET", "/api/me", Some(&owner), None).await;
    assert_eq!((me["username"].as_str(), me["private"].as_bool()), (Some("mom"), Some(false)));
}
