//! Clean-up, in a temporary media folder with a fake Jellyfin and a fake
//! qBittorrent (never a real drive or a real client).

mod common;

use axum::extract::{Form, Path as AxPath};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{TimeDelta, Utc};
use common::*;
use matinee_server::AppState;
use matinee_server::retention::{self, FileInfo, Inputs, Rules, Torrent, legacy::Link};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

fn rules() -> Rules {
    Rules {
        enabled: true,
        movies: true,
        shows: true,
        sports: true,
        require_ended: false,
        min_age_days: 14,
        min_ratio: 2.0,
        emergency: true,
        emergency_unwatched: true,
        min_free_percent: 10,
        movie_categories: vec!["radarr".into(), "matinee-movies".into()],
        show_categories: vec!["sonarr".into(), "matinee-tv".into()],
        sports_categories: vec!["sportarr".into(), "matinee-sports".into()],
    }
}

fn file(id: i64, kind: &str, path: &str, days_old: i64) -> FileInfo {
    FileInfo {
        id,
        title_id: id,
        kind: kind.into(),
        title: format!("T{id}"),
        path: path.into(),
        size: 100,
        added_at: (Utc::now() - TimeDelta::days(days_old)).to_rfc3339(),
        episode_ids: if kind == "movie" { vec![] } else { vec![id * 10] },
        ..Default::default()
    }
}

fn qb(hash: &str, cat: &str, ratio: f64, days_old: i64) -> Torrent {
    Torrent { hash: hash.into(), category: cat.into(), ratio, added_on: (Utc::now() - TimeDelta::days(days_old)).timestamp(), content_path: format!("/dl/{hash}") }
}

fn link(hash: &str, client: &str, cat: &str) -> Link {
    Link { hash: hash.into(), client: client.into(), category: cat.into(), content_path: Some(format!("/dl/{hash}")), added_at: Some((Utc::now() - TimeDelta::days(30)).to_rfc3339()), ..Default::default() }
}

#[test]
fn rules_match_the_janitor() {
    let mut inp = Inputs { now: Utc::now(), watcher: "admin".into(), ..Default::default() };
    let cases = [
        (1, "series", "ok", 30, Some(("a", "qbittorrent", "sonarr", 2.5, 30))),
        (2, "series", "low ratio", 30, Some(("b", "qbittorrent", "sonarr", 1.2, 30))),
        (3, "series", "young file", 3, Some(("c", "qbittorrent", "sonarr", 3.0, 30))),
        (4, "series", "young torrent", 30, Some(("d", "qbittorrent", "sonarr", 3.0, 2))),
        (5, "series", "no link", 30, None),
        (6, "movie", "wrong category", 30, Some(("f", "qbittorrent", "roms", 3.0, 30))),
        (7, "movie", "debrid needs no ratio", 30, Some(("g", "rdtclient", "radarr", 0.0, 30))),
        (8, "series", "unwatched", 30, Some(("h", "qbittorrent", "sonarr", 3.0, 30))),
        (9, "series", "kept", 30, Some(("i", "qbittorrent", "sonarr", 3.0, 30))),
        (10, "movie", "playing", 30, Some(("j", "qbittorrent", "radarr", 3.0, 30))),
        (11, "sports", "watched sports", 30, Some(("k", "qbittorrent", "sportarr", 3.0, 30))),
        (12, "sports", "unwatched sports", 30, Some(("l", "qbittorrent", "sportarr", 3.0, 30))),
    ];
    let mut torrents = HashMap::new();
    for (id, kind, name, age, l) in cases {
        let path = format!("/m/{name}.mkv");
        let mut f = file(id, kind, &path, age);
        f.keep = name == "kept";
        inp.files.push(f);
        if !name.starts_with("unwatched") {
            inp.watched.insert(path.clone(), (true, Some(format!("2026-0{}-01", (id % 9) + 1))));
        }
        if let Some((h, client, cat, ratio, tage)) = l {
            inp.links.insert(path.clone(), vec![link(h, client, cat)]);
            if client == "qbittorrent" {
                torrents.insert(h.to_owned(), qb(h, cat, ratio, tage));
            }
        }
    }
    inp.torrents = Some(torrents);
    inp.playing_titles.insert(10);
    let (files, queue, order) = retention::plan(&inp, &rules());
    let why = |id: i64| files.iter().find(|f| f.file_id == id).unwrap().reasons.join("; ");
    let going: Vec<i64> = queue.iter().map(|q| q.file_id).collect();
    assert_eq!(going, [1, 7, 11], "{files:#?}");
    assert!(why(2).contains("Seed ratio 1.20 (needs 2.0)"));
    assert!(why(3).contains("Arrived 2 days ago (needs 14 days)") || why(3).contains("Arrived 3 days ago (needs 14 days)"), "{}", why(3));
    assert!(why(4).contains("Its download started 2 days ago"));
    assert!(why(5).contains("No record of which download"));
    assert!(why(6).contains("category \"roms\""));
    assert!(why(8).contains("Not watched yet by admin"));
    assert!(why(9).contains("Keep is on"));
    assert!(why(10).contains("Playing right now"));
    assert!(why(12).contains("Not watched yet"));
    // Low space: TV and sports only (watched first, then oldest), never movies,
    // Keep titles, unwatched sports, or anything already going.
    let ranked: Vec<i64> = order.iter().map(|o| o.file_id).collect();
    assert!(!ranked.iter().any(|id| [1, 6, 7, 9, 10, 11, 12].contains(id)), "{ranked:?}");
    assert_eq!(*ranked.last().unwrap(), 8, "unwatched last");
    assert!(ranked.contains(&2) && ranked.contains(&5));
    // The shortest start of that order that frees enough.
    let (pick, short) = retention::emergency_prefix(&order, 250);
    assert_eq!((pick.len(), short), (3, false));
    assert!(retention::emergency_prefix(&order, 10_000).1);
    assert_eq!(retention::needed(50, 1000, 10), 50);

    // Without unwatched allowed, the unwatched episode isn't in the order.
    let mut r = rules();
    r.emergency_unwatched = false;
    assert!(!retention::plan(&inp, &r).2.iter().any(|o| o.file_id == 8));
    // Sports "delete after N days" goes without being watched.
    let f12 = inp.files.iter_mut().find(|f| f.id == 12).unwrap();
    f12.delete_after_days = 7;
    f12.air_date = Some((Utc::now() - TimeDelta::days(8)).format("%Y-%m-%d").to_string());
    let (_, queue, _) = retention::plan(&inp, &rules());
    assert_eq!(queue.iter().find(|q| q.file_id == 12).map(|q| q.policy.as_str()), Some("league"));
    // Switched off: nothing in the normal queue.
    let mut r = rules();
    r.enabled = false;
    assert!(retention::plan(&inp, &r).1.is_empty());
}

/// One clean-up pass at a time in the whole program, so these tests take turns.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Default)]
struct Fake {
    deleted: Vec<(String, String)>,
}

async fn servers(played: Vec<String>, torrents: Value, fake: Arc<Mutex<Fake>>) -> (String, String) {
    let jf = Router::new()
        .route("/Users/AuthenticateByName", post(|| async { Json(json!({"AccessToken": "t"})) }))
        .route("/Users/Me", get(|| async { Json(json!({})) }))
        .route("/Users", get(|| async { Json(json!([{"Name": "admin", "Id": "u1"}, {"Name": "kid", "Id": "u2"}])) }))
        .route(
            "/Users/{id}/Items",
            get(move |AxPath(id): AxPath<String>| {
                let p = played.clone();
                async move {
                    let items: Vec<Value> = if id == "u1" { p.iter().map(|p| json!({"Path": p, "UserData": {"Played": true, "LastPlayedDate": "2026-10-01T00:00:00Z"}})).collect() } else { vec![] };
                    Json(json!({"Items": items}))
                }
            }),
        )
        .route("/Sessions", get(|| async { Json(json!([])) }));
    let f2 = fake.clone();
    let qb = Router::new()
        .route("/api/v2/auth/login", post(|| async { ([("set-cookie", "SID=x; path=/")], "Ok.") }))
        .route("/api/v2/torrents/info", get(move || { let t = torrents.clone(); async move { Json(t) } }))
        .route(
            "/api/v2/torrents/delete",
            post(move |Form(f): Form<HashMap<String, String>>| {
                let fake = f2.clone();
                async move {
                    fake.lock().unwrap().deleted.push((f["hashes"].clone(), f["deleteFiles"].clone()));
                    ""
                }
            }),
        );
    let mut urls = Vec::new();
    for r in [jf, qb] {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        urls.push(format!("http://{}", l.local_addr().unwrap()));
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    }
    (urls.remove(0), urls.remove(0))
}

async fn set(state: &AppState, pairs: &[(&str, Value)]) {
    let mut s = std::collections::BTreeMap::new();
    for (k, v) in pairs {
        s.insert((*k).to_owned(), v.clone());
    }
    state.settings.update(&state.db, s.into_iter().collect(), None).await.unwrap();
}

fn write(p: &Path) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, vec![1u8; 1000]).unwrap();
}

async fn add_file(state: &AppState, title: i64, ep: Option<i64>, path: &Path) -> i64 {
    let id: i64 = sqlx::query_scalar("INSERT INTO media_files (title_id, episode_id, path, size, added_at) VALUES (?, ?, ?, 1000, '2026-01-01T00:00:00Z') RETURNING id")
        .bind(title)
        .bind(ep)
        .bind(path.to_string_lossy().to_string())
        .fetch_one(&state.db)
        .await
        .unwrap();
    if let Some(e) = ep {
        sqlx::query("UPDATE episodes SET file_path = ? WHERE id = ?").bind(path.to_string_lossy().to_string()).bind(e).execute(&state.db).await.unwrap();
    }
    id
}

async fn add_link(state: &AppState, path: &Path, hash: &str, client: &str, cat: &str, content: Option<&Path>) {
    sqlx::query("INSERT INTO file_downloads (path, hash, client, category, content_path, added_at, source, at) VALUES (?, ?, ?, ?, ?, '2026-01-01T00:00:00Z', 'sonarr', '2026-01-01')")
        .bind(path.to_string_lossy().to_string())
        .bind(hash)
        .bind(client)
        .bind(cat)
        .bind(content.map(|c| c.to_string_lossy().to_string()))
        .execute(&state.db)
        .await
        .unwrap();
}

#[tokio::test]
async fn deletes_watched_files_and_their_downloads() {
    let _turn = TURN.lock().await;
    let app = app().await;
    let state = &app.state;
    let media = tempfile::tempdir().unwrap();
    let m = media.path();
    std::fs::write(m.join(".matinee-media"), "").unwrap();
    let show = m.join("Media/TV/Show");
    let (e1p, e2p, e3p) = (show.join("S01E01.mkv"), show.join("S01E02.mkv"), show.join("S01E03.mkv"));
    let pack = m.join("Downloads/sonarr/Show.S01");
    let rdt = m.join("Downloads/debrid-premiumize/sonarr/Show.S01E03");
    for p in [&e1p, &e2p, &e3p, &pack.join("e1.mkv"), &pack.join("e2.mkv"), &rdt.join("e3.mkv")] {
        write(p);
    }
    let t: i64 = sqlx::query_scalar("INSERT INTO titles (kind, title, sort_title, monitored, path, added_at, updated_at, source, source_id) VALUES ('series', 'Show', 'show', 1, ?, '2026', '2026', 'test', 1) RETURNING id")
        .bind(show.to_string_lossy().to_string())
        .fetch_one(&state.db)
        .await
        .unwrap();
    let mut eps = Vec::new();
    for n in 1..=3 {
        let e: i64 = sqlx::query_scalar("INSERT INTO episodes (title_id, season, number, monitored, source_id) VALUES (?, 1, ?, 1, ?) RETURNING id").bind(t).bind(n).bind(n).fetch_one(&state.db).await.unwrap();
        eps.push(e);
    }
    add_file(state, t, Some(eps[0]), &e1p).await;
    add_file(state, t, Some(eps[1]), &e2p).await;
    add_file(state, t, Some(eps[2]), &e3p).await;
    // E01 and E02 come from one season pack; E03 from RDTClient.
    add_link(state, &e1p, "pack", "qbittorrent", "sonarr", None).await;
    add_link(state, &e2p, "pack", "qbittorrent", "sonarr", None).await;
    add_link(state, &e3p, "rdt3", "rdtclient", "sonarr", Some(&rdt)).await;
    let old = (Utc::now() - TimeDelta::days(30)).timestamp();
    let torrents = json!([{"hash": "pack", "category": "sonarr", "ratio": 2.4, "added_on": old, "content_path": pack.to_string_lossy()}]);
    let fake = Arc::new(Mutex::new(Fake::default()));
    // E01 and E03 watched; E02 not.
    let (jf, qbit) = servers(vec![e1p.to_string_lossy().into(), e3p.to_string_lossy().into()], torrents, fake.clone()).await;
    let bin = m.join("Recycle");
    set(
        state,
        &[
            ("health.media_path", json!(m.to_string_lossy())),
            ("library.jellyfin_url", json!(jf)),
            ("library.jellyfin_username", json!("admin")),
            ("library.path_map", json!([])),
            ("qbit.url", json!(qbit)),
            ("cleanup.legacy_dir", json!(m.join("none").to_string_lossy())),
            ("cleanup.recycle_bin", json!(bin.to_string_lossy())),
        ],
    )
    .await;

    // Practice run: shows what would go, deletes nothing.
    let msg = retention::run(state).await.unwrap();
    assert!(msg.starts_with("Practice run: 2 would go"), "{msg}");
    assert!(e1p.exists() && e3p.exists());
    let report = retention::latest(state).await.unwrap().unwrap();
    assert!(report.ok && report.dry_run);
    let e2 = report.files.iter().find(|f| f.path == e2p.to_string_lossy()).unwrap();
    assert!(e2.reasons.iter().any(|r| r.contains("Not watched yet by admin")), "{:?}", e2.reasons);

    // For real.
    set(state, &[("cleanup.dry_run", json!(false))]).await;
    let msg = retention::run(state).await.unwrap();
    assert!(msg.starts_with("Deleted 2 files"), "{msg}");
    assert!(!e1p.exists() && !e3p.exists() && e2p.exists());
    let monitored: Vec<i64> = sqlx::query_scalar("SELECT monitored FROM episodes WHERE title_id = ? ORDER BY number").bind(t).fetch_all(&state.db).await.unwrap();
    assert_eq!(monitored, [0, 1, 0], "only the deleted episodes are unmonitored");
    // The pack stays while E02 needs it; the RDTClient folder goes.
    assert!(fake.lock().unwrap().deleted.is_empty());
    assert!(pack.exists());
    assert!(!rdt.exists(), "debrid download data removed");
    // Into the recycle bin, and back out.
    let (rid, binned): (i64, String) = sqlx::query_as("SELECT id, bin_path FROM recycle_bin WHERE path = ?").bind(e1p.to_string_lossy().to_string()).fetch_one(&state.db).await.unwrap();
    assert!(Path::new(&binned).exists() && binned.starts_with(&*bin.to_string_lossy()));
    retention::restore(state, rid).await.unwrap();
    assert!(e1p.exists());
    let present: i64 = sqlx::query_scalar("SELECT present FROM media_files WHERE path = ?").bind(e1p.to_string_lossy().to_string()).fetch_one(&state.db).await.unwrap();
    assert_eq!(present, 1);

    // Once E02 is watched and goes too, the pack goes with its files.
    sqlx::query("DELETE FROM media_files WHERE path = ?").bind(e1p.to_string_lossy().to_string()).execute(&state.db).await.unwrap();
    std::fs::remove_file(&e1p).unwrap();
    let torrents = json!([{"hash": "pack", "category": "sonarr", "ratio": 2.4, "added_on": old, "content_path": pack.to_string_lossy()}]);
    let (jf, qbit) = servers(vec![e2p.to_string_lossy().into()], torrents, fake.clone()).await;
    set(state, &[("library.jellyfin_url", json!(jf)), ("qbit.url", json!(qbit))]).await;
    state.qbit.reset();
    let msg = retention::run(state).await.unwrap();
    assert!(msg.starts_with("Deleted 1 files"), "{msg}");
    assert_eq!(fake.lock().unwrap().deleted, [("pack".to_owned(), "true".to_owned())]);
}

#[tokio::test]
async fn fails_closed() {
    let _turn = TURN.lock().await;
    let app = app().await;
    let state = &app.state;
    // Not a drive and not marked: refuses.
    let dir = tempfile::tempdir().unwrap();
    set(state, &[("health.media_path", json!(dir.path().to_string_lossy())), ("cleanup.legacy_dir", json!("/nonexistent"))]).await;
    let e = retention::run(state).await.unwrap_err();
    assert!(format!("{e:#}").contains("isn't mounted"), "{e:#}");
    // Marked, but Jellyfin can't be read: refuses too.
    std::fs::write(dir.path().join(".matinee-media"), "").unwrap();
    set(state, &[("library.jellyfin_url", json!("http://127.0.0.1:9"))]).await;
    assert!(retention::run(state).await.is_err());
    let r = retention::latest(state).await.unwrap().unwrap();
    assert!(!r.ok && r.error.is_some());
}

#[tokio::test]
async fn reads_the_old_apps() {
    let app = app().await;
    let state = &app.state;
    let root = tempfile::tempdir().unwrap();
    let legacy = root.path().join("arr");
    std::fs::create_dir_all(legacy.join("sonarr")).unwrap();
    let lib = root.path().join("Media/TV/Show/S01E01.mkv");
    write(&lib);
    let t: i64 = sqlx::query_scalar("INSERT INTO titles (kind, title, sort_title, added_at, updated_at, source, source_id) VALUES ('series', 'Show', 'show', '2026', '2026', 'matinee', 5) RETURNING id").fetch_one(&state.db).await.unwrap();
    sqlx::query("INSERT INTO external_ids (title_id, kind, value) VALUES (?, 'sonarr', '7')").bind(t).execute(&state.db).await.unwrap();
    add_file(state, t, None, &lib).await;
    // A Sonarr database with two imports of the same file (the newer wins) and a keep tag.
    let url = format!("sqlite://{}?mode=rwc", legacy.join("sonarr/sonarr.db").display());
    let db = sqlx::SqlitePool::connect(&url).await.unwrap();
    for q in [
        "CREATE TABLE History (Id INTEGER PRIMARY KEY, EventType INTEGER, DownloadId TEXT, Data TEXT, Date TEXT, SourceTitle TEXT)",
        "CREATE TABLE Tags (Id INTEGER, Label TEXT)",
        "CREATE TABLE Series (Id INTEGER, Tags TEXT)",
        "INSERT INTO Tags VALUES (11, 'keep')",
        "INSERT INTO Series VALUES (7, '[\n  11\n]')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    for (hash, client, date) in [("OLDHASH", "qBittorrent via PIA", "2026-01-01"), ("NEWHASH", "Premiumize via RDTClient", "2026-02-01")] {
        let data = json!({"importedPath": "/data/Media/TV/Show/S01E01.mkv", "downloadClientName": client, "droppedPath": "/data/Downloads/debrid-premiumize/sonarr/Show.S01E01/x.mkv"});
        sqlx::query("INSERT INTO History (EventType, DownloadId, Data, Date) VALUES (3, ?, ?, ?)").bind(hash).bind(data.to_string()).bind(date).execute(&db).await.unwrap();
    }
    db.close().await;
    let m = root.path().to_string_lossy().to_string();
    set(state, &[("cleanup.legacy_dir", json!(legacy.to_string_lossy())), ("library.path_map", json!([format!("/data => {m}")]))]).await;
    let msg = retention::legacy::import(state).await.unwrap();
    assert!(msg.contains("1 of 1 library files linked") && msg.contains("1 titles kept"), "{msg}");
    let (hash, client, content): (String, String, Option<String>) = sqlx::query_as("SELECT hash, client, content_path FROM file_downloads").fetch_one(&state.db).await.unwrap();
    assert_eq!((hash.as_str(), client.as_str()), ("newhash", "rdtclient"));
    assert_eq!(content.as_deref(), Some(format!("{m}/Downloads/debrid-premiumize/sonarr/Show.S01E01").as_str()));
    let keep: i64 = sqlx::query_scalar("SELECT keep FROM titles WHERE id = ?").bind(t).fetch_one(&state.db).await.unwrap();
    assert_eq!(keep, 1);
}

/// Jellyfin retired: its database (a copy) gives the watching from before,
/// for the owner and for clean-up, and never overwrites Matinee's own.
#[tokio::test]
async fn reads_retired_jellyfins_database() {
    let _turn = TURN.lock().await;
    let app = app().await;
    let state = &app.state;
    setup_owner(&app).await;
    let root = tempfile::tempdir().unwrap();
    let (a, b, c) = (root.path().join("Movies/A.mkv"), root.path().join("Movies/B.mkv"), root.path().join("Movies/C.mkv"));
    let mut titles = Vec::new();
    for (i, p) in [&a, &b, &c].into_iter().enumerate() {
        write(p);
        let t: i64 = sqlx::query_scalar("INSERT INTO titles (kind, title, sort_title, added_at, updated_at, source, source_id) VALUES ('movie', ?, ?, '2026', '2026', 'test', ?) RETURNING id")
            .bind(format!("M{i}"))
            .bind(format!("m{i}"))
            .bind(100 + i as i64)
            .fetch_one(&state.db)
            .await
            .unwrap();
        add_file(state, t, None, p).await;
        titles.push(t);
    }
    // Jellyfin saw the files under /data (mapped to the temp folder).
    let jf = root.path().join("jellyfin.db");
    let db = sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rwc", jf.display())).await.unwrap();
    for q in [
        "CREATE TABLE Users (Id TEXT PRIMARY KEY, Username TEXT NOT NULL)",
        "CREATE TABLE BaseItems (Id TEXT PRIMARY KEY, Path TEXT)",
        "CREATE TABLE UserData (ItemId TEXT, UserId TEXT, CustomDataKey TEXT, IsFavorite INTEGER, LastPlayedDate TEXT, PlayCount INTEGER, PlaybackPositionTicks INTEGER, Played INTEGER)",
        "INSERT INTO Users VALUES ('u1', 'admin')",
        "INSERT INTO BaseItems VALUES ('i1', '/data/Movies/A.mkv'), ('i2', '/data/Movies/B.mkv'), ('i3', '/data/Movies/C.mkv'), ('s1', NULL)",
        "INSERT INTO UserData VALUES ('i1', 'u1', 'k', 0, '2026-11-21 06:11:04.374618', 1, 0, 1)",
        "INSERT INTO UserData VALUES ('i2', 'u1', 'k', 0, NULL, 0, 6000000000, 0)",
        "INSERT INTO UserData VALUES ('i3', 'u1', 'k', 0, NULL, 0, 9000000000, 0)",
        "INSERT INTO UserData VALUES ('s1', 'u1', 'k', 0, NULL, 0, 0, 1)",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    db.close().await;
    set(
        state,
        &[
            ("library.jellyfin_url", json!("")),
            ("library.jellyfin_db", json!(jf.to_string_lossy())),
            ("qbit.url", json!("")),
            ("library.path_map", json!([format!("/data => {}", root.path().display())])),
        ],
    )
    .await;
    // Matinee already has newer watching of C: kept.
    sqlx::query("INSERT INTO watch_state (user_id, title_id, played, position) VALUES (1, ?, 0, 42)").bind(titles[2]).execute(&state.db).await.unwrap();
    assert_eq!(matinee_server::library::jellyfin_db::import(state).await.unwrap(), 2);
    let rows: Vec<(i64, bool, i64, Option<String>)> =
        sqlx::query_as("SELECT title_id, played, position, last_played FROM watch_state WHERE user_id = 1 ORDER BY title_id").fetch_all(&state.db).await.unwrap();
    assert_eq!(rows[0], (titles[0], true, 0, Some("2026-11-21T06:11:04.374618Z".into())));
    assert_eq!((rows[1].0, rows[1].1, rows[1].2), (titles[1], false, 600));
    assert_eq!((rows[2].0, rows[2].2), (titles[2], 42));
    // Again: nothing new.
    assert_eq!(matinee_server::library::jellyfin_db::import(state).await.unwrap(), 0);
    // Clean-up counts A as watched (Jellyfin's admin), without Jellyfin running.
    let inp = retention::gather(state).await.unwrap();
    assert_eq!(inp.watcher, "admin");
    assert!(inp.watched.contains_key(&a.to_string_lossy().to_string()));
    assert!(!inp.watched.contains_key(&b.to_string_lossy().to_string()));
}
