//! Library import and scan, against a fake Sonarr and Radarr and a temporary drive.

mod common;

use axum::extract::Query;
use axum::routing::get;
use axum::{Json, Router};
use axum::http::StatusCode;
use common::*;
use serde_json::{Value, json};
use std::collections::HashMap;

#[tokio::test]
async fn import_scan_and_browse() {
    let media = tempfile::tempdir().unwrap();
    let tv = media.path().join("Media/TV/Some Show/Season 1");
    let movies = media.path().join("Media/Movies/A Film (2024)");
    std::fs::create_dir_all(&tv).unwrap();
    std::fs::create_dir_all(&movies).unwrap();
    std::fs::write(tv.join("Some Show - S01E01.mkv"), b"x").unwrap();
    std::fs::write(movies.join("A Film (2024).mkv"), b"y").unwrap();

    let sonarr = Router::new()
        .route("/api/v3/series", get(|| async { Json(json!([{
            "id": 7, "title": "Some Show", "sortTitle": "some show", "year": 2020, "tvdbId": 111, "tmdbId": 222, "imdbId": "tt1",
            "overview": "A show.", "certification": "TV-14", "genres": ["Drama"], "network": "HBO", "path": "/data/Media/TV/Some Show",
            "monitored": true, "statistics": {"episodeFileCount": 1}, "ratings": {"value": 8.5},
            "images": [{"coverType": "poster", "remoteUrl": "https://artworks.thetvdb.com/p.jpg"}]
        }])) }))
        .route("/api/v3/episode", get(|Query(q): Query<HashMap<String, String>>| async move {
            assert_eq!(q.get("seriesId").map(String::as_str), Some("7"));
            Json(json!([
                {"id": 70, "seasonNumber": 1, "episodeNumber": 1, "title": "Pilot", "airDate": "2020-01-01", "episodeFileId": 700, "monitored": true},
                {"id": 71, "seasonNumber": 1, "episodeNumber": 2, "title": "Second", "airDate": "2020-01-08", "monitored": true}
            ]))
        }))
        .route("/api/v3/episodefile", get(|| async { Json(json!([{
            "id": 700, "path": "/data/Media/TV/Some Show/Season 1/Some Show - S01E01.mkv", "size": 1,
            "quality": {"quality": {"name": "WEBDL-1080p"}}, "mediaInfo": {"resolution": "1920x1080", "videoCodec": "h264", "audioCodec": "EAC3", "audioChannels": 5.1}
        }])) }));
    let radarr = Router::new().route("/api/v3/movie", get(|| async { Json(json!([{
        "id": 3, "title": "A Film", "sortTitle": "a film", "year": 2024, "tmdbId": 333, "path": "/data/Media/Movies/A Film (2024)",
        "certification": "PG-13", "genres": ["Comedy"], "hasFile": true,
        "movieFile": {"path": "/data/Media/Movies/A Film (2024)/A Film (2024).mkv", "size": 1, "quality": {"quality": {"name": "Bluray-2160p"}}, "mediaInfo": {"resolution": "3840x2160"}}
    }])) }));
    let serve = |r: Router| async move {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
        url
    };
    let (sonarr_url, radarr_url) = (serve(sonarr).await, serve(radarr).await);
    let config = media.path().join("config.xml");
    std::fs::write(&config, "<Config><ApiKey>k</ApiKey></Config>").unwrap();

    let app = app().await;
    let owner = setup_owner(&app).await;
    let m = media.path().to_string_lossy().to_string();
    let (s, _, _) = app.call("PATCH", "/api/settings", Some(&owner), Some(json!({
        "library.sonarr_url": sonarr_url, "library.sonarr_config": config.to_string_lossy(),
        "library.radarr_url": radarr_url, "library.radarr_config": config.to_string_lossy(),
        "library.sportarr_url": "", "library.jellyfin_url": "",
        "library.path_map": [format!("/data => {m}")],
        "library.roots": [format!("{m}/Media/TV"), format!("{m}/Media/Movies")],
    }))).await;
    assert_eq!(s, StatusCode::OK);

    let summary = matinee_server::library::import::run(&app.state).await.unwrap();
    assert!(summary.starts_with("2 titles, 2 episodes, 2 files"), "{summary}");
    // Running it again changes nothing.
    let again = matinee_server::library::import::run(&app.state).await.unwrap();
    assert!(again.starts_with("2 titles, 2 episodes, 2 files"), "{again}");

    // A new episode file and an unknown file appear; the film disappears.
    std::fs::write(tv.join("Some Show - S01E02.mkv"), b"z").unwrap();
    std::fs::create_dir_all(media.path().join("Media/TV/Stray")).unwrap();
    std::fs::write(media.path().join("Media/TV/Stray/random.mkv"), b"r").unwrap();
    std::fs::remove_file(movies.join("A Film (2024).mkv")).unwrap();
    let scanned = matinee_server::library::scan::run(&app.state).await.unwrap();
    assert!(scanned.contains("2 new, 1 gone, 0 matched now, 1 not matched to a title"), "{scanned}");

    let (_, page, _) = app.call("GET", "/api/library?kind=series", Some(&owner), None).await;
    let show = &page["items"][0];
    assert_eq!(show["title"], "Some Show");
    assert_eq!(show["files"], 2, "both episodes now have files: {show}");
    let id = show["id"].as_i64().unwrap();
    let (_, detail, _) = app.call("GET", &format!("/api/titles/{id}"), Some(&owner), None).await;
    assert_eq!(detail["episodes"][0]["file"]["resolution"], "1920x1080");
    assert!(detail["episodes"][1]["file"].is_object());
    assert!(detail["ids"].as_array().unwrap().iter().any(|p| p[0] == "tvdb" && p[1] == "111"));

    // The film is still listed but nothing is on the drive for it.
    let (_, page, _) = app.call("GET", "/api/library?kind=movie&on_disk=true", Some(&owner), None).await;
    assert_eq!(page["total"], 0);
    let (_, unmatched, _) = app.call("GET", "/api/library/unmatched", Some(&owner), None).await;
    assert!(unmatched[0]["path"].as_str().unwrap().ends_with("Stray/random.mkv"));
    let (_, genres, _) = app.call("GET", "/api/library/genres", Some(&owner), None).await;
    assert_eq!(genres, json!(["Comedy", "Drama"]));

    // Family mode: a kid with no rules sees everything locked.
    let (_, kid_user, _) = app.call("POST", "/api/users", Some(&owner), Some(json!({"username": "kid", "display_name": "Kid", "role": "kid", "password": "kidpassword"}))).await;
    let kid_id = kid_user["id"].as_i64().unwrap();
    let (_, _, kid) = app.call("POST", "/api/login", None, Some(json!({"username": "kid", "password": "kidpassword"}))).await;
    let kid = kid.unwrap();
    let (s, page, _) = app.call("GET", "/api/library", Some(&kid), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(page["total"], 2);
    assert!(page["items"].as_array().unwrap().iter().all(|c| c["locked"] == true), "{page}");
    let (_, home, _) = app.call("GET", "/api/library/home", Some(&kid), None).await;
    assert_eq!(home, json!([]), "home rows only show what's allowed");

    // Up to age 13, locked titles hidden: the PG-13 film shows, the TV-14 show doesn't.
    let rules = json!({"max_age": 13, "show_locked": false});
    let (s, _, _) = app.call("PUT", &format!("/api/family/{kid_id}/rules"), Some(&owner), Some(rules)).await;
    assert_eq!(s, StatusCode::OK);
    let (_, page, _) = app.call("GET", "/api/library", Some(&kid), None).await;
    let names: Vec<&str> = page["items"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
    assert_eq!(names, ["A Film"]);
    let (s, _, _) = app.call("GET", &format!("/api/titles/{id}"), Some(&kid), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "hidden titles stay hidden");

    // The kid asks for the show; the parent approves; now it shows.
    let (s, req, _) = app.call("POST", "/api/requests", Some(&kid), Some(json!({"title_id": id, "note": "please"}))).await;
    assert_eq!(s, StatusCode::OK, "{req}");
    assert_eq!(req["status"], "pending");
    assert_eq!(req["for_kid"], true);
    let (_, again, _) = app.call("POST", "/api/requests", Some(&kid), Some(json!({"title_id": id}))).await;
    assert_eq!(again["id"], req["id"], "asking twice is the same request");
    let (_, pending, _) = app.call("GET", "/api/requests?scope=pending", Some(&owner), None).await;
    assert_eq!(pending.as_array().unwrap().len(), 1);
    let (s, _, _) = app.call("POST", "/api/requests/act/1/wrong-token/approve", None, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "notification buttons need the request's secret");
    let rid = req["id"].as_i64().unwrap();
    let (s, done, _) = app.call("POST", &format!("/api/requests/{rid}/approve"), Some(&owner), Some(json!({}))).await;
    assert_eq!(s, StatusCode::OK, "{done}");
    assert_eq!(done["status"], "available", "on the drive already: ready right away");
    let (_, page, _) = app.call("GET", "/api/library", Some(&kid), None).await;
    assert_eq!(page["total"], 2);
    let (_, grants, _) = app.call("GET", &format!("/api/family/{kid_id}/grants"), Some(&owner), None).await;
    assert_eq!(grants[0]["title"], "Some Show");
    // Kids can't approve, and the weekly quota holds.
    let (s, _, _) = app.call("POST", &format!("/api/requests/{rid}/deny"), Some(&kid), Some(json!({}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    app.call("PUT", &format!("/api/family/{kid_id}/rules"), Some(&owner), Some(json!({"max_age": 13, "weekly_requests": 1}))).await;
    let (s, _, _) = app.call("POST", "/api/requests", Some(&kid), Some(json!({"kind": "movie", "name": "Another Film", "tmdb_id": 999}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "one request a week, already used");

    // Blocklist beats an approval: the kid loses the show until it's unblocked.
    let (s, block, _) = app.call("POST", "/api/blocklist", Some(&owner), Some(json!({"title_id": id, "reason": "too scary"}))).await;
    assert_eq!(s, StatusCode::OK, "{block}");
    let (_, page, _) = app.call("GET", "/api/library", Some(&kid), None).await;
    assert_eq!(page["total"], 1, "{page}");
    let (s, _, _) = app.call("POST", "/api/requests", Some(&owner), Some(json!({"title_id": id}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "blocked titles can't be requested");
    app.call("DELETE", &format!("/api/blocklist/{}", block["id"]), Some(&owner), None).await;
    let (_, page, _) = app.call("GET", "/api/library", Some(&kid), None).await;
    assert_eq!(page["total"], 2);

    // Watchlist and a problem report.
    let film = page["items"].as_array().unwrap().iter().find(|c| c["title"] == "A Film").unwrap()["id"].as_i64().unwrap();
    let (s, _, _) = app.call("POST", "/api/watchlist", Some(&kid), Some(json!({"title_id": film}))).await;
    assert_eq!(s, StatusCode::OK);
    let (_, wl, _) = app.call("GET", "/api/watchlist", Some(&kid), None).await;
    assert_eq!(wl[0]["name"], "A Film");
    let (s, issue, _) = app.call("POST", "/api/issues", Some(&kid), Some(json!({"title_id": film, "kind": "audio", "description": "no sound"}))).await;
    assert_eq!(s, StatusCode::OK, "{issue}");
    let (_, badges, _) = app.call("GET", "/api/badges", Some(&owner), None).await;
    assert_eq!(badges["open_issues"], 1);
    let iid = issue["id"].as_i64().unwrap();
    let (s, _, _) = app.call("POST", &format!("/api/issues/{iid}/resolve"), Some(&kid), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "kids don't close reports");
    app.call("POST", &format!("/api/issues/{iid}/comments"), Some(&owner), Some(json!({"body": "fixed the file"}))).await;
    let (_, done, _) = app.call("POST", &format!("/api/issues/{iid}/resolve"), Some(&owner), None).await;
    assert_eq!(done["status"], "resolved");
    assert_eq!(done["comments"].as_array().unwrap().len(), 2);
    let (_, q, _) = app.call("GET", "/api/requests/quota", Some(&kid), None).await;
    assert_eq!(q["days"], 7);

    // A missing drive never marks files gone.
    let roots = json!({"library.roots": ["/nonexistent/TV"]});
    app.call("PATCH", "/api/settings", Some(&owner), Some(roots)).await;
    assert!(matinee_server::library::scan::run(&app.state).await.is_err());
    let _: Value = Value::Null;
}
