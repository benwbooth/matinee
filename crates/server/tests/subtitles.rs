//! Subtitles for files, against a fake Stremio subtitles add-on, in a
//! temporary library (never a real drive or the real OpenSubtitles).

mod common;

use axum::extract::Path as AxPath;
use axum::routing::get;
use axum::{Json, Router};
use common::*;
use matinee_server::AppState;
use matinee_server::subtitles::files;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};

const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\nHello.\n\n2\n00:00:03,000 --> 00:00:04,000\nSubtitles by www.example.org\n";

async fn set(state: &AppState, pairs: &[(&str, Value)]) {
    let mut s = std::collections::BTreeMap::new();
    for (k, v) in pairs {
        s.insert((*k).to_owned(), v.clone());
    }
    state.settings.update(&state.db, s.into_iter().collect(), None).await.unwrap();
}

/// A fake add-on: answers with whatever `offers` holds; serves the files.
async fn addon(offers: Arc<Mutex<Vec<Value>>>, asked: Arc<Mutex<Vec<String>>>) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let r = Router::new()
        .route(
            "/subtitles/{kind}/{id}/{extra}",
            get(move |AxPath((kind, id, extra)): AxPath<(String, String, String)>| {
                let (o, a) = (offers.clone(), asked.clone());
                async move {
                    a.lock().unwrap().push(format!("{kind}/{id}/{extra}"));
                    Json(json!({ "subtitles": o.lock().unwrap().clone() }))
                }
            }),
        )
        .route("/file/{name}", get(|AxPath(_n): AxPath<String>| async { SRT }));
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    base
}

#[tokio::test]
async fn finds_saves_upgrades_and_blacklists() {
    let app = app().await;
    let state = &app.state;
    let root = tempfile::tempdir().unwrap();
    let show = root.path().join("Show");
    std::fs::create_dir_all(&show).unwrap();
    let video = show.join("Show - S01E02 - Second WEBDL-1080p.mkv");
    std::fs::write(&video, vec![7u8; 300_000]).unwrap();
    let t: i64 = sqlx::query_scalar("INSERT INTO titles (kind, title, sort_title, added_at, updated_at, source, source_id) VALUES ('series', 'Show', 'show', '2026', '2026', 'test', 1) RETURNING id").fetch_one(&state.db).await.unwrap();
    sqlx::query("INSERT INTO external_ids (title_id, kind, value) VALUES (?, 'imdb', 'tt0000001')").bind(t).execute(&state.db).await.unwrap();
    let e: i64 = sqlx::query_scalar("INSERT INTO episodes (title_id, season, number, source_id) VALUES (?, 1, 2, 1) RETURNING id").bind(t).fetch_one(&state.db).await.unwrap();
    let vp = video.to_string_lossy().to_string();
    sqlx::query("INSERT INTO media_files (title_id, episode_id, path, size, release_group, added_at) VALUES (?, ?, ?, 300000, 'ETHEL', '2026')").bind(t).bind(e).bind(&vp).execute(&state.db).await.unwrap();
    sqlx::query("INSERT INTO file_downloads (path, hash, client, source, at, release) VALUES (?, 'h', 'qbittorrent', 'sonarr', '2026', 'Show.S01E02.1080p.WEB.h264-ETHEL')").bind(&vp).execute(&state.db).await.unwrap();
    // A subtitle the user already had, in Spanish, is found and counted.
    std::fs::write(show.join("Show - S01E02 - Second WEBDL-1080p.es.srt"), SRT).unwrap();

    let offers = Arc::new(Mutex::new(Vec::new()));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let base = addon(offers.clone(), asked.clone()).await;
    let offer = |id: &str, release: &str, lang: &str| json!({"id": id, "url": format!("{base}/file/{id}.srt"), "lang": lang, "movieReleaseName": release});
    // Only a poor match at first (another group, 720p HDTV): 86%, below the 90% minimum.
    offers.lock().unwrap().push(offer("1", "Show.S01E02.720p.HDTV.x264-OTHER", "eng"));
    set(state, &[("vpn.proxy_url", json!("")), ("subtitles.languages", json!(["eng", "spa"])), ("subtitles.addons", json!([base.clone()])), ("subtitles.sync", json!(false))]).await;

    let msg = files::run(state).await.unwrap();
    assert!(msg.starts_with("1 missing; searched 1 files, saved 0"), "{msg}");
    assert!(asked.lock().unwrap()[0].starts_with("series/tt0000001:1:2/videoHash="), "{:?}", asked.lock().unwrap());
    let es: String = sqlx::query_scalar("SELECT provider FROM subtitle_files WHERE language = 'spa'").fetch_one(&state.db).await.unwrap();
    assert_eq!(es, "disk");
    // Searched once; the next pass waits (adaptive searching keeps the provider calm).
    let msg = files::run(state).await.unwrap();
    assert!(msg.contains("searched 0 files"), "{msg}");

    // A close match appears (same group and source): 99%, saved and tidied.
    sqlx::query("DELETE FROM subtitle_searches").execute(&state.db).await.unwrap();
    offers.lock().unwrap().push(offer("2", "Show.S01E02.1080p.WEB.H264-ETHEL", "eng"));
    let msg = files::run(state).await.unwrap();
    assert!(msg.contains("saved 1"), "{msg}");
    let saved = show.join("Show - S01E02 - Second WEBDL-1080p.en.srt");
    let body = std::fs::read_to_string(&saved).unwrap();
    assert!(body.contains("Hello.") && !body.contains("www.example.org"), "ad removed: {body}");
    let (score, provider_id): (i64, String) = sqlx::query_as("SELECT score, provider_id FROM subtitle_files WHERE language = 'eng'").fetch_one(&state.db).await.unwrap();
    assert_eq!((score, provider_id.as_str()), (99, "2"));
    assert!(files::run(state).await.unwrap().starts_with("0 missing"));

    // An exact (hash) match turns up: the upgrade swaps it in.
    offers.lock().unwrap().push(json!({"id": "3", "url": format!("{base}/file/3.srt"), "lang": "eng", "m": "h", "movieReleaseName": "whatever"}));
    let msg = files::run(state).await.unwrap();
    assert!(msg.ends_with("upgraded 1"), "{msg}");
    let (score, provider_id): (i64, String) = sqlx::query_as("SELECT score, provider_id FROM subtitle_files WHERE language = 'eng'").fetch_one(&state.db).await.unwrap();
    assert_eq!((score, provider_id.as_str()), (100, "3"));

    // Removing it with "blacklist": never taken again; the next best comes back.
    let owner = setup_owner(&app).await;
    let id: i64 = sqlx::query_scalar("SELECT id FROM subtitle_files WHERE language = 'eng'").fetch_one(&state.db).await.unwrap();
    let (s, _, _) = app.call("DELETE", &format!("/api/subtitles/saved/{id}?blacklist=true"), Some(&owner), None).await;
    assert_eq!(s, 200);
    for _ in 0..50 {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM subtitle_files WHERE language = 'eng'").fetch_one(&state.db).await.unwrap();
        if n == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let pid: String = sqlx::query_scalar("SELECT provider_id FROM subtitle_files WHERE language = 'eng'").fetch_one(&state.db).await.unwrap();
    assert_eq!(pid, "2");

    // The title page view and manual search.
    let (s, v, _) = app.call("GET", &format!("/api/subtitles/title/{t}"), Some(&owner), None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v[0]["missing"], json!([]));
    let (s, offers_v, _) = app.call("GET", &format!("/api/subtitles/file/{}/offers?lang=eng", v[0]["file_id"]), Some(&owner), None).await;
    assert_eq!(s, 200, "{offers_v}");
    let list = offers_v.as_array().unwrap();
    assert_eq!(list.len(), 2, "the blacklisted one is gone: {offers_v}");
    assert!(list[1]["below_minimum"].as_bool().unwrap());
    // Shift saves the player's offset into the file.
    let (s, _, _) = app.call("POST", &format!("/api/subtitles/saved/{}/shift", sqlx::query_scalar::<_, i64>("SELECT id FROM subtitle_files WHERE language = 'eng'").fetch_one(&state.db).await.unwrap()), Some(&owner), Some(json!({"ms": 500}))).await;
    assert_eq!(s, 200);
    assert!(std::fs::read_to_string(&saved).unwrap().contains("00:00:01,500 --> 00:00:02,500"));
    assert!(Path::new(&saved).exists());
}
