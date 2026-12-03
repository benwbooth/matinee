//! Resume points and watched marks: rewatches, marking by hand, and every
//! device hearing of a change.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{Value, json};

async fn state(app: &App, sql: &str, id: i64) -> (bool, i64, i64) {
    sqlx::query_as(sql).bind(id).fetch_one(&app.state.db).await.unwrap()
}

fn continue_ids(home: &Value) -> Vec<i64> {
    home.as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["key"] == "continue")
        .flat_map(|r| r["items"].as_array().cloned().unwrap_or_default())
        .map(|c| c["id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn rewatch_keeps_watched_and_resumes() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    let (movie, file): (i64, i64) = sqlx::query_as(
        "INSERT INTO titles (kind, title, sort_title, added_at, updated_at, source, source_id) VALUES ('movie', 'A Film', 'a film', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', 'radarr', 1);
         INSERT INTO media_files (title_id, path, added_at) VALUES (last_insert_rowid(), '/nowhere/a.mkv', '2026-01-01T00:00:00Z') RETURNING title_id, id",
    )
    .fetch_one(&app.state.db)
    .await
    .unwrap();
    let q = "SELECT played, position, play_count FROM watch_state WHERE title_id = ?";
    let report = |pos: f64| json!({"file_id": file, "position": pos, "duration": 1000.0});

    app.call("POST", "/api/progress", Some(&owner), Some(report(950.0))).await;
    assert_eq!(state(&app, q, movie).await, (true, 0, 1), "watched at 90%");

    // Watching again, stopped half way: still watched, and the point is kept.
    app.call("POST", "/api/progress", Some(&owner), Some(report(400.0))).await;
    assert_eq!(state(&app, q, movie).await, (true, 400, 1));
    let (_, home, _) = app.call("GET", "/api/library/home", Some(&owner), None).await;
    assert_eq!(continue_ids(&home), vec![movie], "rewatch is in Continue watching");

    // Finishing the rewatch counts a second play.
    app.call("POST", "/api/progress", Some(&owner), Some(json!({"file_id": file, "position": 1000.0, "duration": 1000.0, "ended": true}))).await;
    assert_eq!(state(&app, q, movie).await, (true, 0, 2));
    let (_, home, _) = app.call("GET", "/api/library/home", Some(&owner), None).await;
    assert!(continue_ids(&home).is_empty());

    // Unwatched by hand: no mark, no resume point.
    let (s, _, _) = app.call("POST", "/api/watched", Some(&owner), Some(json!({"title_id": movie, "played": false}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(state(&app, q, movie).await, (false, 0, 2));
    let (s, _, _) = app.call("POST", "/api/watched", Some(&owner), Some(json!({"title_id": movie, "played": true}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(state(&app, q, movie).await, (true, 0, 2), "marking doesn't add plays to something already played");
}

#[tokio::test]
async fn mark_seasons_shows_and_catch_up() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    let show: i64 = sqlx::query_scalar(
        "INSERT INTO titles (kind, title, sort_title, added_at, updated_at, source, source_id) VALUES ('series', 'A Show', 'a show', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', 'sonarr', 1) RETURNING id",
    )
    .fetch_one(&app.state.db)
    .await
    .unwrap();
    for (s, n) in [(0, 1), (1, 1), (1, 2), (1, 3), (2, 1), (2, 2)] {
        sqlx::query("INSERT INTO episodes (title_id, season, number, name, source_id) VALUES (?, ?, ?, 'ep', ?)").bind(show).bind(s).bind(n).bind(s * 100 + n).execute(&app.state.db).await.unwrap();
    }
    let watched = || async {
        let v: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT e.season, e.number FROM watch_state w JOIN episodes e ON e.id = w.episode_id WHERE w.played = 1 ORDER BY e.season, e.number",
        )
        .fetch_all(&app.state.db)
        .await
        .unwrap();
        v
    };
    let ep = |s: i64, n: i64| {
        let db = app.state.db.clone();
        async move { sqlx::query_scalar::<_, i64>("SELECT id FROM episodes WHERE season = ? AND number = ?").bind(s).bind(n).fetch_one(&db).await.unwrap() }
    };

    // Catch up to S02E01: every earlier episode outside the specials.
    let e = ep(2, 1).await;
    let (s, _, _) = app.call("POST", "/api/watched", Some(&owner), Some(json!({"episode_id": e, "played": true, "up_to": true}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(watched().await, vec![(1, 1), (1, 2), (1, 3), (2, 1)]);

    // Season 1 unwatched; whole show watched.
    app.call("POST", "/api/watched", Some(&owner), Some(json!({"title_id": show, "season": 1, "played": false}))).await;
    assert_eq!(watched().await, vec![(2, 1)]);
    app.call("POST", "/api/watched", Some(&owner), Some(json!({"title_id": show, "played": true}))).await;
    assert_eq!(watched().await, vec![(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)]);
    let (_, d, _) = app.call("GET", &format!("/api/titles/{show}"), Some(&owner), None).await;
    assert_eq!(d["card"]["watched"], 1.0);

    let (s, _, _) = app.call("POST", "/api/watched", Some(&owner), Some(json!({"played": true}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn devices_hear_of_changes() {
    let app = app().await;
    let owner = setup_owner(&app).await;
    let movie: i64 = sqlx::query_scalar(
        "INSERT INTO titles (kind, title, sort_title, added_at, updated_at, source, source_id) VALUES ('movie', 'A Film', 'a film', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', 'radarr', 1) RETURNING id",
    )
    .fetch_one(&app.state.db)
    .await
    .unwrap();
    // First call: answers at once with the current counter.
    let (s, v, _) = app.call("GET", "/api/watch/changes", Some(&owner), None).await;
    assert_eq!(s, StatusCode::OK);
    let rev = v["rev"].as_u64().unwrap();

    // A waiting device is woken by a change made elsewhere.
    let path = format!("/api/watch/changes?since={rev}");
    let waiting = app.call("GET", &path, Some(&owner), None);
    let change = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        app.call("POST", "/api/watched", Some(&owner), Some(json!({"title_id": movie, "played": true}))).await
    };
    let started = std::time::Instant::now();
    let ((s, v, _), _) = tokio::time::timeout(std::time::Duration::from_secs(5), async { tokio::join!(waiting, change) }).await.expect("woken");
    assert!(started.elapsed() >= std::time::Duration::from_millis(250), "it waited for the change");
    assert_eq!(s, StatusCode::OK);
    assert_ne!(v["rev"].as_u64().unwrap(), rev);
}
