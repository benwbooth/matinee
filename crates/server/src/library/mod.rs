//! The library: what's in the catalog, for browsing. Kids see what their
//! family rules allow (and, if their parent chose, the rest locked).

pub mod images;
pub mod import;
pub mod jellyfin_db;
pub mod scan;

use crate::AppState;
use crate::auth::User;
use crate::error::{AppError, AppResult};
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use matinee_core::*;
use serde::Deserialize;
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/library", get(browse))
        .route("/api/library/home", get(home))
        .route("/api/library/genres", get(genres))
        .route("/api/library/unmatched", get(unmatched))
        .route("/api/titles/{id}", get(detail))
        .route("/api/img", get(images::image))
}

/// The SELECT for cards; `?` = the viewer's user id.
const CARD: &str = "SELECT t.id, t.kind, t.title, t.year, t.poster, t.fanart, t.certification, t.rating,
    CASE WHEN t.kind = 'movie' THEN (SELECT COUNT(*) FROM media_files f WHERE f.title_id = t.id AND f.present = 1 AND f.episode_id IS NULL)
         ELSE (SELECT COUNT(DISTINCT f.episode_id) FROM media_files f WHERE f.title_id = t.id AND f.present = 1 AND f.episode_id IS NOT NULL) END AS files,
    CASE WHEN t.kind = 'movie' THEN 1 ELSE (SELECT COUNT(*) FROM episodes e WHERE e.title_id = t.id AND e.season > 0) END AS episodes,
    CASE WHEN t.kind = 'movie' THEN COALESCE((SELECT w.played FROM watch_state w WHERE w.user_id = ?1 AND w.title_id = t.id), 0)
         ELSE COALESCE((SELECT CAST(COUNT(*) AS REAL) FROM watch_state w JOIN episodes e ON e.id = w.episode_id
              WHERE w.user_id = ?1 AND e.title_id = t.id AND w.played = 1 AND e.season > 0), 0)
              / MAX(1, (SELECT COUNT(*) FROM episodes e WHERE e.title_id = t.id AND e.season > 0)) END AS watched
    FROM titles t";

fn card(r: &sqlx::sqlite::SqliteRow) -> TitleCard {
    TitleCard {
        id: r.get("id"),
        kind: r.get("kind"),
        title: r.get("title"),
        year: r.get("year"),
        poster: r.get("poster"),
        fanart: r.get("fanart"),
        certification: r.get("certification"),
        rating: r.get("rating"),
        files: r.get("files"),
        episodes: r.get("episodes"),
        watched: r.try_get::<f64, _>("watched").unwrap_or(0.0),
        position: None,
        subtitle: None,
        episode_id: None,
        playable: false,
        locked: r.try_get::<bool, _>("locked").unwrap_or(false),
    }
}

#[derive(Deserialize)]
struct BrowseQuery {
    kind: Option<String>,
    q: Option<String>,
    genre: Option<String>,
    sort: Option<String>,
    /// Only titles with something on disk.
    #[serde(default)]
    on_disk: bool,
    offset: Option<i64>,
    limit: Option<i64>,
}

async fn browse(State(state): State<AppState>, user: User, Query(q): Query<BrowseQuery>) -> AppResult<Json<LibraryPage>> {
    let v = crate::family::viewer(&state, &user).await?;
    // Your library: what was added (monitored) or has files, not titles only
    // looked up from Search or Discover (in_library = 0).
    let mut where_ = vec!["(t.in_library = 1 OR t.monitored = 1 OR EXISTS (SELECT 1 FROM media_files f WHERE f.title_id = t.id))".to_owned()];
    let mut binds: Vec<String> = Vec::new();
    // ?1 is the viewer; the filters take ?2, ?3...
    if let Some(k) = q.kind.as_deref().filter(|k| ["movie", "series", "sports"].contains(k)) {
        where_.push(format!("t.kind = ?{}", binds.len() + 2));
        binds.push(k.into());
    }
    if let Some(text) = q.q.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        let p = { let p = format!("?{}", binds.len() + 2); p };
        where_.push(format!("(t.title LIKE {p} OR t.original_title LIKE {p})"));
        binds.push(format!("%{}%", text.replace('%', "")));
    }
    if let Some(g) = q.genre.as_deref().filter(|g| !g.is_empty()) {
        where_.push(format!("EXISTS (SELECT 1 FROM json_each(t.genres) WHERE value = ?{})", binds.len() + 2));
        binds.push(g.into());
    }
    let locked = v.locked_expr();
    let mut sql = format!("SELECT c.*, {locked} AS locked FROM ({CARD}) c WHERE c.id IN (SELECT t.id FROM titles t WHERE {})", where_.join(" AND "));
    if v.kid && !v.show_locked {
        sql.push_str(&format!(" AND NOT {locked}"));
    }
    if q.on_disk {
        sql.push_str(" AND c.files > 0");
    }
    let count_sql = format!("SELECT COUNT(*) FROM ({sql})");
    sql.push_str(match q.sort.as_deref() {
        Some("added") => " ORDER BY (SELECT added_at FROM titles WHERE id = c.id) DESC",
        // Shows: the newest episode on the drive first (by air date), then
        // shows with nothing on the drive by their newest aired episode.
        Some("episode") => " ORDER BY (SELECT MAX(COALESCE(e.air_date_utc, e.air_date)) FROM episodes e WHERE e.title_id = c.id AND e.season > 0
                AND EXISTS (SELECT 1 FROM media_files m WHERE m.episode_id = e.id AND m.present = 1)) DESC NULLS LAST,
            (SELECT MAX(COALESCE(e.air_date_utc, e.air_date)) FROM episodes e WHERE e.title_id = c.id AND e.season > 0
                AND COALESCE(e.air_date_utc, e.air_date) <= strftime('%Y-%m-%dT%H:%M:%SZ', 'now')) DESC NULLS LAST, c.title",
        Some("year") => " ORDER BY c.year DESC NULLS LAST, c.title",
        Some("rating") => " ORDER BY c.rating DESC NULLS LAST, c.title",
        _ => " ORDER BY (SELECT sort_title FROM titles WHERE id = c.id)",
    });
    let (limit, offset) = (q.limit.unwrap_or(120).clamp(1, 500), q.offset.unwrap_or(0).max(0));
    sql.push_str(&format!(" LIMIT {limit} OFFSET {offset}"));
    let mut query = sqlx::query(&sql).bind(user.id);
    let mut count = sqlx::query_scalar::<_, i64>(&count_sql).bind(user.id);
    for b in &binds {
        query = query.bind(b);
        count = count.bind(b);
    }
    let rows = query.fetch_all(&state.db).await?;
    Ok(Json(LibraryPage { items: rows.iter().map(card).collect(), total: count.fetch_one(&state.db).await? }))
}

async fn genres(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<String>>> {
    crate::family::viewer(&state, &user).await?;
    Ok(Json(sqlx::query_scalar("SELECT DISTINCT value FROM titles, json_each(titles.genres) ORDER BY value").fetch_all(&state.db).await?))
}

/// Cards matching `filter`, as this viewer may see them (kids: locked ones
/// only when `with_locked` and their parent shows locked titles).
async fn cards_where(state: &AppState, v: &crate::family::Viewer, filter: &str, order: &str, limit: i64, with_locked: bool) -> AppResult<Vec<TitleCard>> {
    let locked = v.locked_expr();
    let hide = if v.kid && !(with_locked && v.show_locked) { format!(" AND NOT {locked}") } else { String::new() };
    let sql = format!("SELECT c.*, {locked} AS locked FROM ({CARD}) c WHERE {filter}{hide} ORDER BY {order} LIMIT {limit}");
    Ok(sqlx::query(&sql).bind(v.id).fetch_all(&state.db).await?.iter().map(card).collect())
}

async fn home(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<HomeRow>>> {
    let v = crate::family::viewer(&state, &user).await?;
    let uid = user.id;
    let mut rows = Vec::new();

    // Continue watching: started but not finished (rewatches too), newest first.
    let resume = sqlx::query(
        "SELECT w.position, w.last_played, w.title_id, w.episode_id, e.title_id AS series_id, e.season, e.number, e.name,
                EXISTS (SELECT 1 FROM media_files f WHERE f.present = 1 AND
                        (f.episode_id = w.episode_id OR (w.episode_id IS NULL AND f.title_id = w.title_id AND f.episode_id IS NULL))) AS playable
         FROM watch_state w LEFT JOIN episodes e ON e.id = w.episode_id
         WHERE w.user_id = ? AND w.position > 0 ORDER BY w.last_played DESC LIMIT 20",
    )
    .bind(uid)
    .fetch_all(&state.db)
    .await?;
    let mut items = Vec::new();
    for r in resume {
        let tid: Option<i64> = r.get("title_id");
        let sid: Option<i64> = r.get("series_id");
        let Some(id) = tid.or(sid) else { continue };
        if let Some(mut c) = cards_where(&state, &v, &format!("c.id = {id}"), "c.id", 1, false).await?.pop() {
            c.position = Some(r.get("position"));
            c.episode_id = r.get("episode_id");
            c.playable = r.get("playable");
            if sid.is_some() {
                c.subtitle = Some(format!("S{:02}E{:02} · {}", r.get::<i64, _>("season"), r.get::<i64, _>("number"), r.get::<String, _>("name")));
            }
            items.push(c);
        }
    }
    if !items.is_empty() {
        rows.push(HomeRow { key: "continue".into(), title: "Continue watching".into(), items });
    }

    // Up next: for each series with something watched, the first unwatched
    // episode on disk after the furthest one played at all. Played, not only
    // marked watched: players often never report the end (Jellyfin kept
    // episodes Ben watched through at a few minutes in), and starting a later
    // episode means the earlier ones aren't what's next.
    let next = sqlx::query(
        // One row per show: its first such episode (SQLite takes the bare
        // columns from the MIN() row). Newest first by whichever is later:
        // the last time the show was played, or when that episode reached
        // the drive, so a new episode brings its show to the front.
        "SELECT episode_id, title_id, season, number, name FROM (
           SELECT e2.id AS episode_id, e2.title_id, e2.season, e2.number, e2.name,
                  MIN(e2.season * 10000 + e2.number) AS k, l.lp,
                  (SELECT MAX(f.added_at) FROM media_files f WHERE f.episode_id = e2.id AND f.present = 1) AS added
           FROM (SELECT e.title_id, MAX(e.season * 10000 + e.number) AS last, MAX(w.last_played) AS lp
                 FROM watch_state w JOIN episodes e ON e.id = w.episode_id
                 WHERE w.user_id = ? AND (w.played = 1 OR w.position > 0 OR w.last_played IS NOT NULL) AND e.season > 0 GROUP BY e.title_id) l
           JOIN episodes e2 ON e2.title_id = l.title_id AND e2.season * 10000 + e2.number > l.last AND e2.season > 0
           WHERE EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e2.id AND f.present = 1)
             AND NOT EXISTS (SELECT 1 FROM watch_state w2 WHERE w2.user_id = ? AND w2.episode_id = e2.id AND w2.played = 1)
           GROUP BY e2.title_id)
         ORDER BY MAX(COALESCE(replace(lp, ' ', 'T'), ''), COALESCE(added, '')) DESC LIMIT 20",
    )
    .bind(uid)
    .bind(uid)
    .fetch_all(&state.db)
    .await?;
    let mut items = Vec::new();
    for r in next {
        let id: i64 = r.get("title_id");
        if let Some(mut c) = cards_where(&state, &v, &format!("c.id = {id}"), "c.id", 1, false).await?.pop() {
            c.episode_id = Some(r.get("episode_id"));
            c.playable = true;
            c.subtitle = Some(format!("S{:02}E{:02} · {}", r.get::<i64, _>("season"), r.get::<i64, _>("number"), r.get::<String, _>("name")));
            items.push(c);
        }
    }
    if !items.is_empty() {
        rows.push(HomeRow { key: "next".into(), title: "Up next".into(), items });
    }

    let recent = cards_where(&state, &v,
        "c.files > 0",
        "(SELECT MAX(f.added_at) FROM media_files f WHERE f.title_id = c.id AND f.present = 1) DESC",
        24,
        false,
    )
    .await?;
    if !recent.is_empty() {
        rows.push(HomeRow { key: "recent".into(), title: "Recently added".into(), items: recent });
    }
    let favorites = cards_where(&state, &v, &format!("c.id IN (SELECT title_id FROM watch_state WHERE user_id = {uid} AND favorite = 1 AND title_id IS NOT NULL)"), "c.title", 30, false).await?;
    if !favorites.is_empty() {
        rows.push(HomeRow { key: "favorites".into(), title: "Favorites".into(), items: favorites });
    }
    for (kind, label) in [("series", "Shows"), ("movie", "Movies"), ("sports", "Sports")] {
        let items = cards_where(&state, &v, &format!("c.kind = '{kind}' AND c.files > 0"), "c.rating DESC NULLS LAST", 24, false).await?;
        if !items.is_empty() {
            rows.push(HomeRow { key: kind.into(), title: label.into(), items });
        }
    }
    Ok(Json(rows))
}

fn file_info(r: &sqlx::sqlite::SqliteRow) -> FileInfo {
    FileInfo {
        id: r.get("id"),
        path: r.get("path"),
        size: r.get("size"),
        quality: r.get("quality"),
        resolution: r.get("resolution"),
        video_codec: r.get("video_codec"),
        audio_codec: r.get("audio_codec"),
        audio_channels: r.get("audio_channels"),
        hdr: r.get("hdr"),
        languages: r.get("languages"),
        subtitles: r.get("subtitles"),
        duration: r.get("duration"),
        release_group: r.get("release_group"),
        present: r.get("present"),
    }
}

async fn detail(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<TitleDetail>> {
    let v = crate::family::viewer(&state, &user).await?;
    let uid = user.id;
    let card = cards_where(&state, &v, &format!("c.id = {id}"), "c.id", 1, true).await?.pop().ok_or(AppError::NotFound)?;
    let t = sqlx::query("SELECT * FROM titles WHERE id = ?").bind(id).fetch_one(&state.db).await?;
    let ids: Vec<(String, String)> = sqlx::query_as("SELECT kind, value FROM external_ids WHERE title_id = ? ORDER BY kind").bind(id).fetch_all(&state.db).await?;
    let files: Vec<FileInfo> = sqlx::query("SELECT * FROM media_files WHERE title_id = ? ORDER BY path").bind(id).fetch_all(&state.db).await?.iter().map(file_info).collect();
    let eps = sqlx::query(
        "SELECT e.*, COALESCE(w.played, 0) AS played, COALESCE(w.position, 0) AS position
         FROM episodes e LEFT JOIN watch_state w ON w.episode_id = e.id AND w.user_id = ?
         WHERE e.title_id = ? ORDER BY e.season, e.number",
    )
    .bind(uid)
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let episodes = eps
        .iter()
        .map(|r| {
            let eid: i64 = r.get("id");
            EpisodeRow {
                id: eid,
                season: r.get("season"),
                number: r.get("number"),
                name: r.get("name"),
                overview: r.get("overview"),
                air_date: r.get("air_date"),
                runtime: r.get("runtime"),
                played: r.get("played"),
                position: r.get("position"),
                file: None,
            }
        })
        .collect::<Vec<_>>();
    let ep_files = sqlx::query("SELECT * FROM media_files WHERE title_id = ? AND episode_id IS NOT NULL").bind(id).fetch_all(&state.db).await?;
    let mut episodes = episodes;
    for r in &ep_files {
        let eid: i64 = r.get("episode_id");
        if let Some(e) = episodes.iter_mut().find(|e| e.id == eid) {
            e.file = Some(file_info(r));
        }
    }
    let credits = sqlx::query(
        "SELECT p.id, p.name, p.image, c.role, c.character FROM credits c JOIN people p ON p.id = c.person_id WHERE c.title_id = ? ORDER BY c.ord",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?
    .iter()
    .map(|r| Credit { person_id: r.get("id"), name: r.get("name"), role: r.get("role"), character: r.get("character"), image: r.get("image") })
    .collect();
    let mut collections = Vec::new();
    let cols: Vec<(i64, String)> = sqlx::query_as("SELECT c.id, c.name FROM collections c JOIN collection_titles ct ON ct.collection_id = c.id WHERE ct.title_id = ?")
        .bind(id)
        .fetch_all(&state.db)
        .await?;
    for (cid, name) in cols {
        let titles = cards_where(&state, &v, &format!("c.id IN (SELECT title_id FROM collection_titles WHERE collection_id = {cid})"), "c.year", 50, false).await?;
        collections.push(CollectionRef { id: cid, name, titles });
    }
    let ws = sqlx::query("SELECT played, position, favorite FROM watch_state WHERE user_id = ? AND title_id = ?").bind(uid).bind(id).fetch_optional(&state.db).await?;
    Ok(Json(TitleDetail {
        card,
        original_title: t.get("original_title"),
        overview: t.get("overview"),
        status: t.get("status"),
        runtime: t.get("runtime"),
        genres: serde_json::from_str(t.get::<String, _>("genres").as_str()).unwrap_or_default(),
        studio: t.get("studio"),
        first_aired: t.get("first_aired"),
        last_aired: t.get("last_aired"),
        release_digital: t.get("release_digital"),
        release_physical: t.get("release_physical"),
        in_cinemas: t.get("in_cinemas"),
        path: t.get("path"),
        monitored: t.get("monitored"),
        source: t.get("source"),
        trailer: t.get("trailer"),
        ids,
        episodes,
        files,
        credits,
        collections,
        played: ws.as_ref().map(|r| r.get("played")).unwrap_or(false),
        position: ws.as_ref().map(|r| r.get("position")).unwrap_or(0),
        favorite: ws.as_ref().map(|r| r.get("favorite")).unwrap_or(false),
    }))
}

async fn unmatched(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<UnmatchedFile>>> {
    if user.role != Role::Owner {
        return Err(AppError::Forbidden);
    }
    let rows: Vec<(i64, String, i64, String)> =
        sqlx::query_as("SELECT id, path, size, added_at FROM media_files WHERE title_id IS NULL AND present = 1 ORDER BY path").fetch_all(&state.db).await?;
    Ok(Json(rows.into_iter().map(|(id, path, size, added_at)| UnmatchedFile { id, path, size, added_at }).collect()))
}
