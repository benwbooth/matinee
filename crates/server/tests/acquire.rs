//! The importer, in a temporary library and download folder (never a real drive).

mod common;

use common::*;
use matinee_server::acquire::{catalog, importer, store};
use matinee_server::AppState;
use std::path::Path;

async fn title(state: &AppState, kind: &str, name: &str, year: i64, path: &Path) -> i64 {
    sqlx::query_scalar("INSERT INTO titles (kind, title, sort_title, year, monitored, path, added_at, updated_at, source, source_id, runtime) VALUES (?, ?, ?, ?, 1, ?, '2026-01-01', '2026-01-01', 'test', ?, 45) RETURNING id")
        .bind(kind)
        .bind(name)
        .bind(name.to_lowercase())
        .bind(year)
        .bind(path.to_string_lossy().to_string())
        .bind(year)
        .fetch_one(&state.db)
        .await
        .unwrap()
}

async fn episode(state: &AppState, t: i64, season: i64, number: i64, name: &str) -> i64 {
    sqlx::query_scalar("INSERT INTO episodes (title_id, season, number, name, air_date, air_date_utc, monitored, source_id, runtime) VALUES (?, ?, ?, ?, '2025-01-01', '2025-01-01T00:00:00Z', 1, ?, 45) RETURNING id")
        .bind(t)
        .bind(season)
        .bind(number)
        .bind(name)
        .bind(season * 100 + number)
        .fetch_one(&state.db)
        .await
        .unwrap()
}

fn write(p: &Path, bytes: usize) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, vec![0u8; bytes]).unwrap();
}

#[tokio::test]
async fn imports_like_sonarr_and_radarr() {
    let app = app().await;
    let state = &app.state;
    store::seed(state).await.unwrap();
    let root = tempfile::tempdir().unwrap();
    let lib = root.path().join("Media/TV/Star Trek - Voyager");
    let dl = root.path().join("Downloads");
    let show = title(state, "series", "Star Trek: Voyager", 1995, &lib).await;
    let e1 = episode(state, show, 3, 7, "Sacred Ground").await;
    let e2 = episode(state, show, 3, 8, "Future's End (1)").await;
    let e3 = episode(state, show, 3, 9, "Future's End (2)").await;

    // One episode.
    write(&dl.join("Star.Trek.Voyager.S03E07.1080p.WEB-DL.DDP5.1.H.264-GRP/Star.Trek.Voyager.S03E07.1080p.WEB-DL.DDP5.1.H.264-GRP.mkv"), 4000);
    let cat = catalog::load(state).await.unwrap();
    let rel = "Star.Trek.Voyager.S03E07.1080p.WEB-DL.DDP5.1.H.264-GRP";
    let plans = importer::plan(state, &cat, show, &[e1], rel, &dl.join(rel)).unwrap();
    assert_eq!(plans.len(), 1);
    let want = lib.join("Season 3/Star Trek - Voyager - S03E07 - Sacred Ground WEBDL-1080p.mkv");
    assert_eq!(plans[0].dest, want);
    importer::apply(state, &plans, rel).await.unwrap();
    assert!(want.exists(), "imported");
    assert!(dl.join(rel).join(format!("{rel}.mkv")).exists(), "the download keeps seeding (hardlink)");
    let fp: Option<String> = sqlx::query_scalar("SELECT file_path FROM episodes WHERE id = ?").bind(e1).fetch_one(&state.db).await.unwrap();
    assert_eq!(fp.as_deref(), Some(want.to_string_lossy().as_ref()));

    // A worse release for the same episode: not an upgrade.
    let worse = "Star.Trek.Voyager.S03E07.720p.HDTV.x264-LOL";
    write(&dl.join(worse).join(format!("{worse}.mkv")), 3000);
    let cat = catalog::load(state).await.unwrap();
    assert!(matches!(importer::plan(state, &cat, show, &[e1], worse, &dl.join(worse)), Err(importer::Problem::NotUpgrade(_))));

    // A better one replaces it (the old file goes).
    let better = "Star.Trek.Voyager.S03E07.2160p.WEB-DL.DDP5.1.H.265-GRP";
    write(&dl.join(better).join(format!("{better}.mkv")), 9000);
    let plans = importer::plan(state, &cat, show, &[e1], better, &dl.join(better)).unwrap();
    assert_eq!(plans[0].replaces, vec![want.to_string_lossy().to_string()]);
    importer::apply(state, &plans, better).await.unwrap();
    assert!(!want.exists(), "old file removed");
    assert!(lib.join("Season 3/Star Trek - Voyager - S03E07 - Sacred Ground WEBDL-2160p.mkv").exists());

    // A double episode in one file, a sample and a text file in the folder.
    let pack = "Star.Trek.Voyager.S03E08-E09.1080p.BluRay.x264-GRP";
    write(&dl.join(pack).join(format!("{pack}.mkv")), 8000);
    write(&dl.join(pack).join("sample/sample.mkv"), 100);
    write(&dl.join(pack).join("info.nfo"), 10);
    let cat = catalog::load(state).await.unwrap();
    let plans = importer::plan(state, &cat, show, &[e2, e3], pack, &dl.join(pack)).unwrap();
    assert_eq!(plans.len(), 1, "sample left out");
    assert_eq!(plans[0].episode_ids, vec![e2, e3]);
    assert_eq!(plans[0].dest, lib.join("Season 3/Star Trek - Voyager - S03E08-E09 - Future's End Bluray-1080p.mkv"));

    // A program in the download: refused at once.
    let bad = "Star.Trek.Voyager.S03E08.1080p.WEB-DL-EVIL";
    write(&dl.join(bad).join("video.mkv.exe"), 50);
    write(&dl.join(bad).join("readme.txt"), 5);
    let p = importer::plan(state, &cat, show, &[e2], bad, &dl.join(bad)).unwrap_err();
    assert!(p.immediate() && matches!(p, importer::Problem::Dangerous(_)));

    // Only an archive: no video, refused at once (there's no unpacker).
    let arc = "Star.Trek.Voyager.S03E08.1080p.WEB-DL-RAR";
    write(&dl.join(arc).join("part.rar"), 50);
    let p = importer::plan(state, &cat, show, &[e2], arc, &dl.join(arc)).unwrap_err();
    assert!(p.immediate() && matches!(p, importer::Problem::NoVideo(_)));

    // The download drive gone: never blamed on the download.
    let gone = root.path().join("Unmounted/Downloads/x");
    assert!(matches!(importer::plan(state, &cat, show, &[e2], "x", &gone), Err(importer::Problem::DeadMount(_))));

    // A movie: the biggest video, named as Radarr names it.
    let mdir = root.path().join("Media/Movies/Star Trek - Insurrection (1998)");
    let movie = title(state, "movie", "Star Trek: Insurrection", 1998, &mdir).await;
    let mrel = "Star.Trek.Insurrection.1998.2160p.UHD.BluRay.REMUX.HDR.HEVC-GRP";
    write(&dl.join(mrel).join(format!("{mrel}.mkv")), 20000);
    write(&dl.join(mrel).join("extras.mkv"), 300);
    let cat = catalog::load(state).await.unwrap();
    let plans = importer::plan(state, &cat, movie, &[], mrel, &dl.join(mrel)).unwrap();
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].dest, mdir.join("Star Trek - Insurrection (1998) Remux-2160p.mkv"));
}

#[tokio::test]
async fn sports_parts_like_sportarr() {
    let app = app().await;
    let state = &app.state;
    store::seed(state).await.unwrap();
    let root = tempfile::tempdir().unwrap();
    let lib = root.path().join("Media/Sports/UFC");
    let dl = root.path().join("Downloads");
    let ufc = title(state, "sports", "UFC", 1993, &lib).await;
    sqlx::query("UPDATE titles SET monitored_parts = 'Main Card' WHERE id = ?").bind(ufc).execute(&state.db).await.unwrap();
    let ppv = episode(state, ufc, 2026, 26, "UFC 329 McGregor vs Holloway 2").await;
    let fnight = episode(state, ufc, 2026, 34, "UFC Fight Night 285 Hernandez vs Rodrigues").await;
    sqlx::query("UPDATE episodes SET event_id = 'ev-1662647', event_type = 'ppv' WHERE id = ?").bind(ppv).execute(&state.db).await.unwrap();
    sqlx::query("UPDATE episodes SET event_id = 'ev-2291638', event_type = 'fightnight' WHERE id = ?").bind(fnight).execute(&state.db).await.unwrap();
    let cat = catalog::load(state).await.unwrap();

    // Main Card is wanted, Prelims aren't; releases match by number.
    assert_eq!(cat.match_release("UFC.329.McGregor.vs.Holloway.2.Main.Card.1080p.WEB-DL.H264-nVa"), Some((ufc, vec![ppv])));
    let e = &cat.episodes[&ppv];
    assert!(cat.sports_want(e, "Main Card", true).is_some());
    assert!(cat.sports_want(e, "Prelims", true).is_none());

    let rel = "UFC.329.McGregor.vs.Holloway.2.Main.Card.1080p.WEB-DL.H264-nVa";
    write(&dl.join(rel).join(format!("{rel}.mkv")), 9000);
    let plans = importer::plan(state, &cat, ufc, &[ppv], rel, &dl.join(rel)).unwrap();
    assert_eq!(plans[0].dest, lib.join("Season 2026/UFC - S2026E26 - pt3 - UFC 329 McGregor vs Holloway 2 - WEBDL-1080p - {sportarr-ev-1662647}.mkv"));
    importer::apply(state, &plans, rel).await.unwrap();
    let cat = catalog::load(state).await.unwrap();
    // On disk now: no longer missing (a 1080p file is below the WEB 2160p cutoff, so still upgradable).
    assert!(matches!(cat.sports_want(&cat.episodes[&ppv], "Main Card", false), Some(catalog::Want::Upgrade(_))), "now on disk");

    // A Fight Night's main card is part 2.
    let rel = "UFC.Fight.Night.285.Main.Card.720p.WEB.h264-VERUM";
    write(&dl.join(rel).join(format!("{rel}.mkv")), 5000);
    let plans = importer::plan(state, &cat, ufc, &[fnight], rel, &dl.join(rel)).unwrap();
    assert_eq!(plans[0].dest.file_name().unwrap().to_string_lossy(), "UFC - S2026E34 - pt2 - UFC Fight Night 285 Hernandez vs Rodrigues - WEBDL-720p - {sportarr-ev-2291638}.mkv");
}

#[tokio::test]
async fn takes_over_from_radarr() {
    use axum::routing::get;
    use axum::{Json, Router};
    use serde_json::json;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;

    let media = tempfile::tempdir().unwrap();
    let busy = Arc::new(AtomicI64::new(1));
    let b2 = busy.clone();
    let radarr = Router::new()
        .route("/api/v3/movie", get(|| async { Json(json!([{
            "id": 3, "title": "A Film", "sortTitle": "a film", "year": 2024, "tmdbId": 333, "path": "/data/Media/Movies/A Film (2024)",
            "monitored": true, "minimumAvailability": "released", "hasFile": false
        }])) }))
        .route("/api/v3/queue", get(move || { let b = b2.load(Ordering::SeqCst); async move { Json(json!({"totalRecords": b, "records": []})) } }))
        .route("/api/v3/blocklist", get(|| async { Json(json!({"records": [{"movieId": 3, "sourceTitle": "A.Film.2024.1080p.WEB-DL-BAD", "date": "2026-11-01T00:00:00Z", "message": "stalled"}]})) }))
        .route("/api/v3/history", get(|| async { Json(json!({"records": [{"eventType": "grabbed", "sourceTitle": "A.Film.2024.2160p.WEB-DL-GOOD", "date": "2026-11-02T00:00:00Z", "movieId": 3}]})) }));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, radarr).await.unwrap() });
    let config = media.path().join("config.xml");
    std::fs::write(&config, "<Config><ApiKey>k</ApiKey></Config>").unwrap();

    let app = app().await;
    let state = &app.state;
    let m = media.path().to_string_lossy().to_string();
    let mut set = matinee_core::SettingsUpdate::new();
    for (k, v) in [
        ("library.radarr_url", json!(url)),
        ("library.radarr_config", json!(config.to_string_lossy())),
        ("library.sonarr_url", json!("")),
        ("library.sportarr_url", json!("")),
        ("library.jellyfin_url", json!("")),
        ("library.path_map", json!([format!("/data => {m}")])),
    ] {
        set.insert(k.into(), v);
    }
    state.settings.update(&state.db, set, None).await.unwrap();
    matinee_server::library::import::run(state).await.unwrap();

    // Radarr still downloading: refused.
    let err = matinee_server::acquire::movies::takeover_radarr(state).await.unwrap_err();
    assert!(err.to_string().contains("still downloading"), "{err}");

    busy.store(0, Ordering::SeqCst);
    let msg = matinee_server::acquire::movies::takeover_radarr(state).await.unwrap();
    assert!(msg.contains("Took over 1 movies, 1 blocklisted releases and 1 history entries"), "{msg}");
    let (source, sid): (String, i64) = sqlx::query_as("SELECT source, source_id FROM titles WHERE title = 'A Film'").fetch_one(&state.db).await.unwrap();
    assert_eq!((source.as_str(), sid), ("matinee", 333), "keyed by TMDB from now on");
    assert_eq!(state.settings.text("acquire.movie_mode"), "matinee");
    assert_eq!(state.settings.text("library.radarr_url"), "");
    let blocked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM release_blocklist WHERE release_title = 'A.Film.2024.1080p.WEB-DL-BAD' AND title_id IS NOT NULL").fetch_one(&state.db).await.unwrap();
    assert_eq!(blocked, 1);
    // The library import no longer touches movies (and keeps them).
    matinee_server::library::import::run(state).await.ok();
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM titles WHERE kind = 'movie'").fetch_one(&state.db).await.unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn takes_over_from_sonarr() {
    use axum::extract::Path as AxPath;
    use axum::routing::get;
    use axum::{Json, Router};
    use serde_json::json;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;

    let media = tempfile::tempdir().unwrap();
    let busy = Arc::new(AtomicI64::new(1));
    let b2 = busy.clone();
    let ep = |id: i64, s: i64, n: i64, name: &str| json!({"id": id, "seriesId": 7, "seasonNumber": s, "episodeNumber": n, "title": name, "airDate": "2025-01-01", "airDateUtc": "2025-01-01T00:00:00Z", "monitored": true, "episodeFileId": 0});
    let eps = json!([ep(70, 1, 1, "Pilot"), ep(71, 1, 2, "Second"), ep(72, 1, 3, "Gone From TVDB")]);
    let sonarr = Router::new()
        .route("/api/v3/series", get(|| async { Json(json!([{
            "id": 7, "title": "A Show", "sortTitle": "a show", "year": 2025, "tvdbId": 777, "path": "/data/Media/TV/A Show (2025)",
            "monitored": true, "seriesType": "standard", "monitorNewItems": "all", "statistics": {"episodeFileCount": 0}
        }])) }))
        .route("/api/v3/episode", get(move || { let e = eps.clone(); async move { Json(e) } }))
        .route("/api/v3/queue", get(move || { let b = b2.load(Ordering::SeqCst); async move { Json(json!({"totalRecords": b, "records": [{"title": "A.Show.S01E02.1080p"}]})) } }))
        .route("/api/v3/blocklist", get(|| async { Json(json!({"records": [{"seriesId": 7, "sourceTitle": "A.Show.S01E01.1080p.WEB-DL-BAD", "date": "2026-11-01T00:00:00Z"}]})) }))
        .route("/api/v3/history", get(|| async { Json(json!({"records": [{"eventType": "downloadFolderImported", "sourceTitle": "A.Show.S01E01.2160p.WEB-DL-GOOD", "date": "2026-11-02T00:00:00Z", "seriesId": 7, "episodeId": 70}]})) }));
    let skyhook = Router::new().route(
        "/v1/tvdb/shows/en/{tvdb}",
        get(|AxPath(tvdb): AxPath<i64>| async move {
            let e = |id: i64, s: i64, n: i64, name: &str, air: &str| json!({"tvdbId": id, "seasonNumber": s, "episodeNumber": n, "title": name, "airDate": air});
            Json(match tvdb {
                777 => json!({"tvdbId": 777, "title": "A Show", "firstAired": "2025-01-01", "status": "continuing", "seasons": [{"seasonNumber": 1}, {"seasonNumber": 2}],
                    "episodes": [e(9001, 1, 1, "Pilot", "2025-01-01"), e(9002, 1, 2, "Second (Renamed)", "2025-01-08"), e(9003, 2, 1, "New Season", "2099-01-01"), e(9004, 0, 1, "A Special", "2025-06-01")]}),
                _ => json!({"tvdbId": tvdb, "title": "Another Show", "firstAired": "2020-01-01", "originalLanguage": "ja", "genres": ["Anime"],
                    "episodes": [e(1, 1, 1, "One", "2020-01-01"), e(2, 2, 1, "Two", "2021-01-01"), e(3, 2, 2, "Three", "2021-01-08")]}),
            })
        }),
    );
    let serve = |r: Router| async move {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
        url
    };
    let sonarr_url = serve(sonarr).await;
    let skyhook_url = serve(skyhook).await;
    let config = media.path().join("config.xml");
    std::fs::write(&config, "<Config><ApiKey>k</ApiKey></Config>").unwrap();

    let app = app().await;
    let state = &app.state;
    let m = media.path().to_string_lossy().to_string();
    let mut set = matinee_core::SettingsUpdate::new();
    for (k, v) in [
        ("library.sonarr_url", json!(sonarr_url)),
        ("library.sonarr_config", json!(config.to_string_lossy())),
        ("library.radarr_url", json!("")),
        ("library.sportarr_url", json!("")),
        ("library.jellyfin_url", json!("")),
        ("library.path_map", json!([format!("/data => {m}")])),
        ("metadata.skyhook_url", json!(skyhook_url)),
        ("naming.tv_root", json!(format!("{m}/Media/TV"))),
    ] {
        set.insert(k.into(), v);
    }
    state.settings.update(&state.db, set, None).await.unwrap();
    matinee_server::library::import::run(state).await.unwrap();

    let err = matinee_server::acquire::series::takeover_sonarr(state).await.unwrap_err();
    assert!(err.to_string().contains("still has 1 in its queue (A.Show.S01E02.1080p)"), "{err}");

    busy.store(0, Ordering::SeqCst);
    let msg = matinee_server::acquire::series::takeover_sonarr(state).await.unwrap();
    assert!(msg.contains("Took over 1 shows (1 refreshed from TVDB), 1 blocklisted releases and 1 history entries"), "{msg}");
    let (id, source, sid): (i64, String, i64) = sqlx::query_as("SELECT id, source, source_id FROM titles WHERE title = 'A Show'").fetch_one(&state.db).await.unwrap();
    assert_eq!((source.as_str(), sid), ("matinee", 777), "keyed by TVDB from now on");
    assert_eq!(state.settings.text("acquire.series_mode"), "matinee");
    assert_eq!(state.settings.text("library.sonarr_url"), "");
    let eps: Vec<(i64, i64, i64, String, bool)> = sqlx::query_as("SELECT source_id, season, number, name, monitored FROM episodes WHERE title_id = ? ORDER BY season, number").bind(id).fetch_all(&state.db).await.unwrap();
    assert_eq!(
        eps,
        vec![
            (9004, 0, 1, "A Special".to_string(), false),
            (9001, 1, 1, "Pilot".to_string(), true),
            (9002, 1, 2, "Second (Renamed)".to_string(), true),
            (9003, 2, 1, "New Season".to_string(), true),
        ],
        "Sonarr's episodes keep their monitoring and get TVDB ids; the new season is monitored, the new special isn't; the episode TVDB dropped (no file) is gone"
    );
    let blocked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM release_blocklist WHERE title_id = ?").bind(id).fetch_one(&state.db).await.unwrap();
    assert_eq!(blocked, 1);

    // A later refresh is a no-op.
    let again = matinee_server::acquire::series::refresh_one(state, id, 777).await.unwrap();
    assert_eq!((again.added, again.removed), (0, 0));

    // A request for season 2 of a show not here yet: only season 2 is monitored.
    let add = matinee_server::acquire::series::AddSeries { tvdb: 888, seasons: vec![2], ..Default::default() };
    let other = matinee_server::acquire::series::add_series(state, &add).await.unwrap();
    let (path, kind): (String, String) = sqlx::query_as("SELECT path, series_type FROM titles WHERE id = ?").bind(other).fetch_one(&state.db).await.unwrap();
    assert!(path.starts_with(&format!("{m}/Media/TV/Another Show")), "{path}");
    assert_eq!(kind, "anime");
    let monitored: Vec<(i64, i64, bool)> = sqlx::query_as("SELECT season, number, monitored FROM episodes WHERE title_id = ? ORDER BY season, number").bind(other).fetch_all(&state.db).await.unwrap();
    assert_eq!(monitored, vec![(1, 1, false), (2, 1, true), (2, 2, true)]);
    // Asked for again with every season: season 1 joins.
    let add = matinee_server::acquire::series::AddSeries { tvdb: 888, ..Default::default() };
    matinee_server::acquire::series::add_series(state, &add).await.unwrap();
    let n: i64 = sqlx::query_scalar("SELECT SUM(monitored) FROM episodes WHERE title_id = ?").bind(other).fetch_one(&state.db).await.unwrap();
    assert_eq!(n, 3);
}

#[tokio::test]
async fn takes_over_from_sportarr() {
    use axum::extract::Path as AxPath;
    use axum::routing::get;
    use axum::{Json, Router};
    use serde_json::json;

    let media = tempfile::tempdir().unwrap();
    let ep = |id: i64, n: i64, name: &str, date: &str| json!({"id": id, "seriesId": 1, "seasonNumber": 2026, "episodeNumber": n, "title": name, "airDate": date, "airDateUtc": format!("{date}T00:00:00Z"), "monitored": true, "episodeFileId": 0});
    let eps = json!([ep(10, 1, "UFC 324 Gaethje vs Pimblett", "2026-01-24"), ep(11, 2, "UFC Fight Night 290 Old Name", "2026-11-21")]);
    let sportarr = Router::new()
        .route("/api/v3/series", get(|| async { Json(json!([{
            "id": 1, "title": "UFC", "sortTitle": "ufc", "year": 1993, "tvdbId": 900000079, "path": "/data/Media/Sports/UFC",
            "monitored": true, "seriesType": "standard", "statistics": {"episodeFileCount": 0}
        }])) }))
        .route("/api/v3/episode", get(move || { let e = eps.clone(); async move { Json(e) } }))
        .route("/api/v3/queue", get(|| async { Json(json!({"totalRecords": 0, "records": []})) }))
        .route("/api/v3/history", get(|| async { Json(json!({"records": [{"eventType": "downloadFolderImported", "sourceTitle": "UFC.324.Main.Card.1080p", "date": "2026-01-25T00:00:00Z", "seriesId": 0, "episodeId": 10}]})) }))
        .route("/api/leagues", get(|| async { Json(json!([{"id": 1, "externalId": "lg-000079", "monitoredParts": "Main Card", "monitoredEventTypes": "PPV,FightNight"}])) }))
        .route("/api/events", get(|| async { Json(json!([
            {"id": 10, "externalId": "ev-487491", "title": "UFC 324 Gaethje vs Pimblett", "monitoredParts": "Main Card", "files": []},
            {"id": 11, "externalId": "ev-2609704", "title": "UFC Fight Night 290 Old Name", "monitoredParts": "Main Card", "files": []}
        ])) }))
        .route("/api/blocklist", get(|| async { Json(json!({"blocklist": [{"eventId": 11, "title": "UFC.Fight.Night.290.1080p-BAD", "message": "qBittorrent error", "blockedAt": "2026-08-03T03:12:46Z"}]})) }));
    let hub = Router::new().route(
        "/api/v2/json/schedule/league/{league}/{season}",
        get(|AxPath((league, season)): AxPath<(String, i64)>| async move {
            assert_eq!(league, "lg-000079");
            let e = |id: &str, name: &str, date: &str| json!({"idEvent": id, "strEvent": name, "dateEvent": date, "strTimestamp": format!("{date}T22:00:00+00:00"), "strSeason": date[..4].to_string()});
            Json(json!({"data": {"schedule": if season == chrono::Datelike::year(&chrono::Utc::now()) as i64 + 1 {
                vec![e("ev-9000001", "UFC 340 Future vs Fight", "2099-03-01"), e("ev-9000002", "Dana Whites Contender Series Week 1", "2099-08-01"), e("ev-9000003", "UFC Fight Night 300 Main vs Event", "2099-02-01")]
            } else if season == 2026 {
                vec![e("ev-487491", "UFC 324 Gaethje vs Pimblett", "2026-01-24"), e("ev-2609704", "UFC Fight Night 294 Procházka vs Stirling", "2026-11-21")]
            } else { vec![] }}}))
        }),
    );
    let serve = |r: Router| async move {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
        url
    };
    let sportarr_url = serve(sportarr).await;
    let hub_url = serve(hub).await;
    let config = media.path().join("config.xml");
    std::fs::write(&config, "<Config><ApiKey>k</ApiKey></Config>").unwrap();

    let app = app().await;
    let state = &app.state;
    let m = media.path().to_string_lossy().to_string();
    let mut set = matinee_core::SettingsUpdate::new();
    for (k, v) in [
        ("library.sportarr_url", json!(sportarr_url)),
        ("library.sportarr_config", json!(config.to_string_lossy())),
        ("library.sonarr_url", json!("")),
        ("library.radarr_url", json!("")),
        ("library.jellyfin_url", json!("")),
        ("library.path_map", json!([format!("/data => {m}")])),
        ("metadata.sports_url", json!(hub_url)),
        // No real ESPN in tests.
        ("metadata.espn_url", json!("")),
    ] {
        set.insert(k.into(), v);
    }
    state.settings.update(&state.db, set, None).await.unwrap();
    matinee_server::library::import::run(state).await.unwrap();

    let msg = matinee_server::acquire::leagues::takeover_sportarr(state).await.unwrap();
    assert!(msg.contains("Took over 1 leagues (3 new events from sportarr.net), 1 blocklisted releases and 1 history entries"), "{msg}");
    let (id, source, sid): (i64, String, i64) = sqlx::query_as("SELECT id, source, source_id FROM titles WHERE title = 'UFC'").fetch_one(&state.db).await.unwrap();
    assert_eq!((source.as_str(), sid), ("matinee", 79));
    assert_eq!(state.settings.text("acquire.sports_mode"), "matinee");
    assert_eq!(state.settings.text("library.sportarr_url"), "");
    let eps: Vec<(String, i64, i64, String, bool, Option<String>)> =
        sqlx::query_as("SELECT event_id, season, number, name, monitored, monitored_parts FROM episodes WHERE title_id = ? ORDER BY season, number").bind(id).fetch_all(&state.db).await.unwrap();
    let main = Some("Main Card".to_string());
    let next = (chrono::Datelike::year(&chrono::Utc::now()) + 1) as i64;
    assert_eq!(
        eps,
        vec![
            ("ev-487491".into(), 2026, 1, "UFC 324 Gaethje vs Pimblett".into(), true, main.clone()),
            ("ev-2609704".into(), 2026, 2, "UFC Fight Night 294 Procházka vs Stirling".into(), true, main.clone()),
            // New events: numbered in date order, monitored by the league's event types.
            ("ev-9000003".into(), next.min(2099), 1, "UFC Fight Night 300 Main vs Event".into(), true, main.clone()),
            ("ev-9000001".into(), next.min(2099), 2, "UFC 340 Future vs Fight".into(), true, main.clone()),
            ("ev-9000002".into(), next.min(2099), 3, "Dana Whites Contender Series Week 1".into(), false, main.clone()),
        ]
        .into_iter()
        .map(|(a, s, n, b, c, d): (String, i64, i64, String, bool, Option<String>)| (a, if s == 2026 { 2026 } else { 2099 }, n, b, c, d))
        .collect::<Vec<_>>()
    );
    let blocked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM release_blocklist WHERE title_id = ? AND episode_ids IS NOT NULL").bind(id).fetch_one(&state.db).await.unwrap();
    assert_eq!(blocked, 1);
    // Refreshing again adds nothing.
    let again = matinee_server::acquire::leagues::refresh_one(state, id, "lg-000079").await.unwrap();
    assert_eq!(again.added, 0);
}

#[tokio::test]
async fn espn_fills_in_sports_events() {
    use axum::extract::Path as AxPath;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::{Json, Router};
    use serde_json::json;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::Arc;

    let y = chrono::Datelike::year(&chrono::Utc::now()) as i64 + 1;
    // 0: sportarr.net lists one event; 1: it lists the Fight Night too; 2: it's down.
    let round = Arc::new(AtomicU8::new(0));
    let r2 = round.clone();
    let hub = Router::new().route(
        "/api/v2/json/schedule/league/{league}/{season}",
        get(move |AxPath((_, season)): AxPath<(String, i64)>| {
            let r = r2.load(Ordering::SeqCst);
            async move {
                if r == 2 {
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }
                let e = |id: &str, name: &str, date: String| json!({"idEvent": id, "strEvent": name, "dateEvent": date, "strTimestamp": format!("{date}T22:00:00+00:00"), "strSeason": season.to_string()});
                let mut list = Vec::new();
                if season == y {
                    list.push(e("ev-1", "UFC 400 Alpha vs Bravo", format!("{y}-03-01")));
                    if r >= 1 {
                        list.push(e("ev-2", "UFC Fight Night 300 Charlie vs Delta", format!("{y}-03-08")));
                    }
                }
                Json(json!({"data": {"schedule": list}})).into_response()
            }
        }),
    );
    let espn = Router::new().route(
        "/apis/site/v2/sports/mma/ufc/scoreboard",
        get(move |q: axum::extract::Query<std::collections::HashMap<String, String>>| async move {
            let season: i64 = q.get("dates").and_then(|d| d.parse().ok()).unwrap_or(0);
            let list = if season == y {
                json!([
                    {"id": "601", "date": format!("{y}-03-01T22:00Z"), "name": "UFC 400: Alpha vs. Bravo"},
                    {"id": "602", "date": format!("{y}-03-08T22:00Z"), "name": "UFC Fight Night: Charlie vs. Delta"}
                ])
            } else {
                json!([])
            };
            Json(json!({"events": list}))
        }),
    );
    let serve = |r: Router| async move {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
        url
    };
    let hub_url = serve(hub).await;
    let espn_url = serve(espn).await;
    let app = app().await;
    let state = &app.state;
    let mut set = matinee_core::SettingsUpdate::new();
    set.insert("metadata.sports_url".into(), json!(hub_url));
    set.insert("metadata.espn_url".into(), json!(espn_url));
    state.settings.update(&state.db, set, None).await.unwrap();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO titles (kind, title, sort_title, monitored, added_at, updated_at, source, source_id, monitored_parts, event_types) VALUES ('sports', 'UFC', 'ufc', 1, '2026-01-01', '2026-01-01', 'matinee', 79, 'Main Card', 'PPV,FightNight') RETURNING id",
    )
    .fetch_one(&state.db)
    .await
    .unwrap();
    let events = || async {
        sqlx::query_as::<_, (String, i64, String, bool, String)>("SELECT event_id, number, name, monitored, event_type FROM episodes WHERE title_id = ? ORDER BY number").bind(id).fetch_all(&state.db).await.unwrap()
    };
    use matinee_server::acquire::leagues::refresh_one;

    // ESPN adds the Fight Night sportarr.net doesn't list yet (not the event it does).
    refresh_one(state, id, "lg-1").await.unwrap();
    assert_eq!(
        events().await,
        vec![
            ("ev-1".into(), 1, "UFC 400 Alpha vs Bravo".into(), true, "ppv".into()),
            ("espn-602".into(), 2, "UFC Fight Night Charlie vs Delta".into(), true, "fightnight".into()),
        ]
    );
    // sportarr.net lists it now: it takes the id and name, keeps its number.
    round.store(1, Ordering::SeqCst);
    refresh_one(state, id, "lg-1").await.unwrap();
    assert_eq!(
        events().await,
        vec![
            ("ev-1".into(), 1, "UFC 400 Alpha vs Bravo".into(), true, "ppv".into()),
            ("ev-2".into(), 2, "UFC Fight Night 300 Charlie vs Delta".into(), true, "fightnight".into()),
        ]
    );
    // sportarr.net down: ESPN alone, and nothing is doubled up.
    round.store(2, Ordering::SeqCst);
    refresh_one(state, id, "lg-1").await.unwrap();
    assert_eq!(events().await.len(), 2);
}
