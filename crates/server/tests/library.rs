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

    // Kids wait for family rules.
    app.call("POST", "/api/users", Some(&owner), Some(json!({"username": "kid", "display_name": "Kid", "role": "kid", "password": "kidpassword"}))).await;
    let (_, _, kid) = app.call("POST", "/api/login", None, Some(json!({"username": "kid", "password": "kidpassword"}))).await;
    let (s, _, _) = app.call("GET", "/api/library", Some(&kid.unwrap()), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // A missing drive never marks files gone.
    let roots = json!({"library.roots": ["/nonexistent/TV"]});
    app.call("PATCH", "/api/settings", Some(&owner), Some(roots)).await;
    assert!(matinee_server::library::scan::run(&app.state).await.is_err());
    let _: Value = Value::Null;
}
