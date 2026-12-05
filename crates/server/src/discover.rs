//! Discover: rows of things to watch or ask for (trending, popular, coming
//! soon, by genre), beyond what's in the library. From TMDB when a key is
//! set, else from Cinemeta (Stremio's public catalog, no key). Every item is
//! matched against the library, requests and the blocklist so cards can say
//! Available / Requested / Blocked, and movies say whether they're out on
//! digital or disc yet ("On video", with a filter for only those). Another
//! filter ("Released only") leaves out what isn't out yet.

use crate::auth::User;
use crate::error::{AppError, AppResult};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use matinee_core::*;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/discover", get(rows))
        .route("/api/discover/genres", get(genres))
        .route("/api/discover/search", get(search))
        .route("/api/discover/row/{key}", get(row_page))
        .route("/api/discover/open", axum::routing::post(open))
}

#[derive(Deserialize)]
struct OpenRequest {
    kind: String,
    #[serde(default)]
    tmdb_id: Option<i64>,
    #[serde(default)]
    tvdb_id: Option<i64>,
    #[serde(default)]
    imdb_id: Option<String>,
}

/// A Discover title's page: puts it in the catalog unmonitored (nothing is
/// downloaded; its page then offers Stream and Add) and returns its id.
/// Grown-ups only: kids ask for things instead.
async fn open(State(state): State<AppState>, user: User, Json(r): Json<OpenRequest>) -> AppResult<Json<i64>> {
    if !matches!(user.role, Role::Owner | Role::Adult) {
        return Err(AppError::Forbidden);
    }
    let ids = [("tmdb", r.tmdb_id.map(|x| x.to_string())), ("tvdb", r.tvdb_id.map(|x| x.to_string())), ("imdb", r.imdb_id.clone())];
    for (kind, v) in &ids {
        if let Some(v) = v.as_ref().filter(|v| !v.is_empty() && *v != "0") {
            let found: Option<i64> = sqlx::query_scalar(
                "SELECT x.title_id FROM external_ids x JOIN titles t ON t.id = x.title_id WHERE x.kind = ? AND x.value = ? AND t.kind = ? LIMIT 1",
            )
            .bind(kind)
            .bind(v)
            .bind(if r.kind == "movie" { "movie" } else { "series" })
            .fetch_optional(&state.db)
            .await?;
            if let Some(id) = found {
                return Ok(Json(id));
            }
        }
    }
    let fail = |e: anyhow::Error| crate::error::bad(format!("Couldn't look that up: {e:#}"));
    // Looked up, not added: a title made here stays out of the library
    // until someone presses Add (which monitors it).
    let newest: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM titles").fetch_one(&state.db).await?;
    let id = if r.kind == "movie" {
        let tmdb = match r.tmdb_id.filter(|x| *x > 0) {
            Some(t) => t,
            None => {
                let imdb = r.imdb_id.clone().ok_or_else(|| crate::error::bad("That movie has no id to look up."))?;
                crate::acquire::metadata::search_titles(&state, "movie", &format!("imdb:{imdb}")).await.map_err(fail)?.first().and_then(|m| m.tmdb_id).ok_or_else(|| crate::error::bad("Couldn't find that movie."))?
            }
        };
        crate::acquire::movies::add_movie(&state, &crate::acquire::movies::AddMovie { tmdb, monitored: Some(false), ..Default::default() }).await.map_err(fail)?
    } else {
        // TMDB's own lists carry only TMDB's id: ask it for TheTVDB's and
        // IMDb's (shows are added by TheTVDB's id, as Sonarr does).
        let (mut tvdb_id, mut imdb_id) = (r.tvdb_id.filter(|x| *x > 0), r.imdb_id.clone().filter(|x| !x.is_empty()));
        if tvdb_id.is_none() && let Some(t) = r.tmdb_id.filter(|x| *x > 0) {
            let key = tmdb_key(&state);
            if !key.is_empty()
                && let Ok(v) = fetch(&state, &format!("{TMDB}/tv/{t}/external_ids?api_key={key}")).await
            {
                tvdb_id = v.get("tvdb_id").and_then(Value::as_i64).filter(|x| *x > 0);
                if imdb_id.is_none() {
                    imdb_id = v.get("imdb_id").and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_owned);
                }
            }
        }
        let tvdb = match tvdb_id {
            Some(t) => t,
            None => {
                let imdb = imdb_id.ok_or_else(|| crate::error::bad("That show has no id to look up."))?;
                crate::acquire::metadata::search_titles(&state, "series", &format!("imdb:{imdb}")).await.map_err(fail)?.first().and_then(|m| m.tvdb_id).ok_or_else(|| crate::error::bad("Couldn't find that show."))?
            }
        };
        let req = crate::acquire::series::AddSeries { tvdb, monitored: Some(false), monitor: "none".into(), ..Default::default() };
        crate::acquire::series::add_series(&state, &req).await.map_err(fail)?
    };
    if id > newest {
        sqlx::query("UPDATE titles SET in_library = 0 WHERE id = ? AND monitored = 0").bind(id).execute(&state.db).await?;
    }
    Ok(Json(id))
}

const CINEMETA: &str = "https://v3-cinemeta.strem.io";
const TMDB: &str = "https://api.themoviedb.org/3";
const TMDB_IMG: &str = "https://image.tmdb.org/t/p";

/// The rows, in order (key, title).
pub const ROWS: &[(&str, &str)] = &[
    ("trending", "Trending"),
    ("popular_movies", "Popular movies"),
    ("popular_series", "Popular shows"),
    ("upcoming_movies", "Coming soon"),
    ("upcoming_series", "New shows"),
    ("top_movies", "Top rated movies"),
    ("top_series", "Top rated shows"),
];

/// Genre rows after the main ones: (key, title, movie or series, Cinemeta's
/// genre name, TMDB's genre id for that kind).
pub const GENRE_ROWS: &[(&str, &str, &str, &str, i64)] = &[
    ("genre_action", "Action movies", "movie", "Action", 28),
    ("genre_comedy", "Comedies", "movie", "Comedy", 35),
    ("genre_scifi", "Science fiction", "movie", "Sci-Fi", 878),
    ("genre_thriller", "Thrillers", "movie", "Thriller", 53),
    ("genre_horror", "Horror", "movie", "Horror", 27),
    ("genre_crime_shows", "Crime shows", "series", "Crime", 80),
    ("genre_comedy_shows", "Comedy shows", "series", "Comedy", 35),
    ("genre_drama_shows", "Drama shows", "series", "Drama", 18),
    ("genre_scifi_shows", "Sci-fi and fantasy shows", "series", "Sci-Fi", 10765),
    ("genre_animation", "Animated movies", "movie", "Animation", 16),
    ("genre_animated_shows", "Animated shows", "series", "Animation", 16),
    ("genre_family", "Family movies", "movie", "Family", 10751),
    ("genre_romance", "Romance", "movie", "Romance", 10749),
    ("genre_mystery", "Mysteries", "movie", "Mystery", 9648),
    ("genre_adventure", "Adventure", "movie", "Adventure", 12),
    ("genre_fantasy", "Fantasy", "movie", "Fantasy", 14),
    ("genre_war", "War", "movie", "War", 10752),
    ("genre_western", "Westerns", "movie", "Western", 37),
    ("genre_history", "History", "movie", "History", 36),
    ("genre_documentary", "Documentaries", "movie", "Documentary", 99),
    ("genre_docuseries", "Docuseries", "series", "Documentary", 99),
    ("genre_reality", "Reality TV", "series", "Reality-TV", 10764),
];

/// Erotica: only for a grown-up with Incognito on, and only from TMDB
/// (Cinemeta has no such genre). Always the last row and the last genre.
pub const EROTICA: (&str, &str) = ("genre_erotica", "Erotica");
/// TMDB keywords: erotic, erotic movie, erotic film, erotica, erotic
/// thriller, erotic romance, erotic comedy (TMDB has no erotica genre).
const EROTICA_KEYWORDS: &str = "256466%7C190370%7C343572%7C325693%7C207767%7C298666%7C302868";

/// Incognito is on for this grown-up's device.
fn incognito(user: &User) -> bool {
    !user.tracked()
}

fn is_erotica(genre: Option<&str>) -> bool {
    genre.is_some_and(|g| g.eq_ignore_ascii_case(EROTICA.1))
}

/// The rows Discover shows: the main ones as `discover.rows` says (empty =
/// all), then the genre rows (all of them unless that list names some),
/// then Erotica while Incognito is on.
fn shown_rows(state: &AppState, incognito: bool) -> Vec<(&'static str, &'static str)> {
    let enabled = state.settings.list("discover.rows");
    let on = |k: &str| enabled.is_empty() || enabled.iter().any(|e| e == k);
    let names_genres = enabled.iter().any(|e| e.starts_with("genre_"));
    let mut out: Vec<(&str, &str)> = ROWS.iter().filter(|(k, _)| on(k)).copied().collect();
    out.extend(GENRE_ROWS.iter().filter(|g| !names_genres || on(g.0)).map(|g| (g.0, g.1)));
    if incognito && !tmdb_key(state).is_empty() {
        out.push(EROTICA);
    }
    out
}

fn known_row(key: &str, incognito: bool) -> bool {
    ROWS.iter().any(|(k, _)| *k == key) || GENRE_ROWS.iter().any(|g| g.0 == key) || (incognito && key == EROTICA.0)
}

/// TMDB's movie genres aren't the TV ones: the movie ids (`a|b` = either)
/// for a genre name, if movies have it. TV's combined genres ("Sci-Fi &
/// Fantasy") are both movie genres, as Seerr shows them.
fn movie_genre_ids(name: &str) -> Option<String> {
    let n = name.to_lowercase();
    Some(match n.as_str() {
        "sci-fi & fantasy" => "878|14".into(),
        "action & adventure" => "28|12".into(),
        "war & politics" => "10752".into(),
        "kids" => "10751".into(),
        _ => return TMDB_GENRES.iter().find(|(id, g)| **id < 10759 && g.eq_ignore_ascii_case(name)).map(|(id, _)| id.to_string()),
    })
}

/// TMDB's TV genres aren't the movie ones: the TV id for a genre name, if TV has it.
fn tv_genre_id(name: &str) -> Option<i64> {
    let n = name.to_lowercase();
    Some(match n.as_str() {
        "action" | "adventure" | "action & adventure" => 10759,
        "science fiction" | "fantasy" | "sci-fi & fantasy" => 10765,
        "war" | "war & politics" => 10768,
        "animation" => 16, "comedy" => 35, "crime" => 80, "documentary" => 99, "drama" => 18, "family" => 10751,
        "mystery" => 9648, "western" => 37, "kids" => 10762, "news" => 10763, "reality" => 10764, "soap" => 10766, "talk" => 10767,
        _ => return None,
    })
}

static CACHE: LazyLock<Mutex<HashMap<String, (Instant, Value)>>> = LazyLock::new(Default::default);
static DIRECT: LazyLock<reqwest::Client> = LazyLock::new(|| reqwest::Client::builder().user_agent(crate::indexers::USER_AGENT).build().expect("HTTP client"));
/// Catalog addresses being fetched in the background right now.
static REFRESHING: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(Default::default);
const FRESH: Duration = Duration::from_secs(1800);

/// A catalog, cached: fresh copies straight away; an older copy straight
/// away too while a new one is fetched in the background (the VPN can take
/// most of a minute for Cinemeta's 600 KB show catalog when it went through
/// the VPN; Discover never waits on a fetch). Only the very first fetch waits.
async fn fetch(state: &AppState, url: &str) -> anyhow::Result<Value> {
    let cached = CACHE.lock().unwrap().get(url).cloned();
    if let Some((at, v)) = cached {
        if at.elapsed() >= FRESH {
            refresh_later(state, url);
        }
        return Ok(v);
    }
    fetch_now(state, url).await
}

async fn fetch_now(state: &AppState, url: &str) -> anyhow::Result<Value> {
    // Public catalogs, fetched directly: only torrent traffic goes through the VPN.
    let _ = state;
    let v: Value = DIRECT.get(url).timeout(Duration::from_secs(60)).send().await?.error_for_status()?.json().await?;
    let mut c = CACHE.lock().unwrap();
    if c.len() > 400 {
        c.retain(|_, (at, _)| at.elapsed() < FRESH);
    }
    c.insert(url.to_owned(), (Instant::now(), v.clone()));
    Ok(v)
}

fn refresh_later(state: &AppState, url: &str) {
    if !REFRESHING.lock().unwrap().insert(url.to_owned()) {
        return;
    }
    let (state, url) = (state.clone(), url.to_owned());
    tokio::spawn(async move {
        if let Err(e) = fetch_now(&state, &url).await {
            tracing::warn!("discover: couldn't refresh {url}: {e:#}");
        }
        REFRESHING.lock().unwrap().remove(&url);
    });
}

/// Keeps every row's first page fetched (task discover_warm), so Discover
/// opens at once.
pub async fn warm(state: &AppState) -> anyhow::Result<String> {
    let mut failed = Vec::new();
    let mut n = 0;
    for (k, _) in shown_rows(state, false) {
        // Fetched now when missing; an old copy refreshes in the background.
        match row_items(state, k, 1, None, Filters::default()).await {
            Ok(items) => {
                n += 1;
                let ids: Vec<i64> = items.iter().filter(|i| i.kind == "movie").filter_map(|i| i.tmdb_id).collect();
                video_dates(state, &ids, Duration::from_secs(30)).await;
                // And the same row with the filters on (Released only is the default).
                let _ = row_items(state, k, 1, None, Filters { video: false, released: true }).await;
                let _ = row_items(state, k, 1, None, Filters { video: true, released: true }).await;
            }
            Err(e) => failed.push(format!("{k}: {e:#}")),
        }
    }
    if !failed.is_empty() && n == 0 {
        anyhow::bail!("{}", failed.join("; "));
    }
    Ok(if failed.is_empty() { format!("{n} rows ready") } else { format!("{n} rows ready; {}", failed.join("; ")) })
}

fn tmdb_key(state: &AppState) -> String {
    state.settings.text("tmdb.api_key")
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn from_cinemeta(v: &Value) -> DiscoverItem {
    let kind = if s(v, "type") == "series" { "series" } else { "movie" };
    let year = s(v, "releaseInfo").get(..4).and_then(|y| y.parse().ok()).or_else(|| s(v, "year").get(..4).and_then(|y| y.parse().ok()));
    DiscoverItem {
        kind: kind.into(),
        name: s(v, "name"),
        year,
        overview: s(v, "description"),
        poster: Some(s(v, "poster")).filter(|p| !p.is_empty()),
        backdrop: Some(s(v, "background")).filter(|p| !p.is_empty()),
        rating: s(v, "imdbRating").parse().ok(),
        genres: v.get("genres").or(v.get("genre")).and_then(Value::as_array).map(|a| a.iter().filter_map(|g| g.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
        imdb_id: Some(s(v, "imdb_id")).filter(|i| !i.is_empty()).or_else(|| Some(s(v, "id")).filter(|i| i.starts_with("tt"))),
        tmdb_id: v.get("moviedb_id").and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))),
        ..Default::default()
    }
}

static TMDB_GENRES: LazyLock<HashMap<i64, &'static str>> = LazyLock::new(|| {
    [
        (28, "Action"), (12, "Adventure"), (16, "Animation"), (35, "Comedy"), (80, "Crime"), (99, "Documentary"), (18, "Drama"), (10751, "Family"),
        (14, "Fantasy"), (36, "History"), (27, "Horror"), (10402, "Music"), (9648, "Mystery"), (10749, "Romance"), (878, "Science Fiction"),
        (53, "Thriller"), (10752, "War"), (37, "Western"), (10759, "Action & Adventure"), (10762, "Kids"), (10763, "News"), (10764, "Reality"),
        (10765, "Sci-Fi & Fantasy"), (10766, "Soap"), (10767, "Talk"), (10768, "War & Politics"),
    ]
    .into_iter()
    .collect()
});

fn from_tmdb(v: &Value, default_kind: &str) -> Option<DiscoverItem> {
    let media = v.get("media_type").and_then(Value::as_str).unwrap_or(default_kind);
    let kind = match media {
        "movie" => "movie",
        "tv" | "series" => "series",
        _ => return None,
    };
    let date = s(v, if kind == "movie" { "release_date" } else { "first_air_date" });
    Some(DiscoverItem {
        kind: kind.into(),
        name: s(v, if kind == "movie" { "title" } else { "name" }),
        year: date.get(..4).and_then(|y| y.parse().ok()),
        overview: s(v, "overview"),
        poster: Some(s(v, "poster_path")).filter(|p| !p.is_empty()).map(|p| format!("{TMDB_IMG}/w500{p}")),
        backdrop: Some(s(v, "backdrop_path")).filter(|p| !p.is_empty()).map(|p| format!("{TMDB_IMG}/w1280{p}")),
        rating: v.get("vote_average").and_then(Value::as_f64).filter(|r| *r > 0.0),
        genres: v.get("genre_ids").and_then(Value::as_array).map(|a| a.iter().filter_map(|g| g.as_i64().and_then(|g| TMDB_GENRES.get(&g).map(|n| n.to_string()))).collect()).unwrap_or_default(),
        tmdb_id: v.get("id").and_then(Value::as_i64),
        release_date: date.get(..10).map(str::to_owned),
        ..Default::default()
    })
}

/// One page of a row (TMDB: 20 a page; Cinemeta: up to 100, skip-based).
/// Discover's filters (TMDB applies them to its discover lists itself; the
/// rest are filtered after annotate, see `filtered`).
#[derive(Clone, Copy, Default)]
struct Filters {
    /// Only movies out on digital or disc (shows stay).
    video: bool,
    /// Only what's out already (first release or first episode by today).
    released: bool,
}

async fn row_items(state: &AppState, key: &str, page: i64, genre: Option<&str>, f: Filters) -> anyhow::Result<Vec<DiscoverItem>> {
    let tk = tmdb_key(state);
    let video = f.video && !tk.is_empty();
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    // Out on digital or disc by today, in any country; and out at all.
    let mut on_video = if video { format!("&with_release_type=4%7C5&release_date.lte={today}") } else { String::new() };
    if f.released {
        on_video.push_str(&format!("&primary_release_date.lte={today}"));
    }
    let aired = if f.released { format!("&first_air_date.lte={today}") } else { String::new() };
    let mark = |mut it: DiscoverItem| {
        if video && it.kind == "movie" {
            it.on_video = true;
        }
        it
    };
    // Erotica (its row, or picked as a genre): popular movies with TMDB's
    // erotic keywords, narrowed by another genre picked in its See all.
    if key == EROTICA.0 || is_erotica(genre) {
        if tk.is_empty() || key.ends_with("_series") {
            return Ok(Vec::new());
        }
        let also = if key == EROTICA.0 { genre.filter(|g| !is_erotica(Some(g))) } else { None };
        let with_genres = match also.map(movie_genre_ids) {
            Some(None) => return Ok(Vec::new()),
            Some(Some(g)) => format!("&with_genres={}", g.replace('|', "%7C")),
            None => String::new(),
        };
        let v = fetch(state, &format!("{TMDB}/discover/movie?sort_by=popularity.desc&vote_count.gte=40&with_keywords={EROTICA_KEYWORDS}{with_genres}{on_video}&page={page}&api_key={tk}")).await?;
        return Ok(v.get("results").and_then(Value::as_array).into_iter().flatten().filter_map(|r| from_tmdb(r, "movie")).map(mark).collect());
    }
    // A genre row: that genre's popular movies or shows.
    if let Some(&(_, _, kind, cinemeta, tmdb)) = GENRE_ROWS.iter().find(|g| g.0 == key) {
        // Another genre picked in its See all: that genre's popular ones of the same kind.
        if genre.is_some() {
            return Box::pin(row_items(state, if kind == "movie" { "popular_movies" } else { "popular_series" }, page, genre, f)).await;
        }
        if !tk.is_empty() {
            let (path, k, extra) = if kind == "movie" { ("discover/movie", "movie", on_video.as_str()) } else { ("discover/tv", "tv", aired.as_str()) };
            let v = fetch(state, &format!("{TMDB}/{path}?sort_by=popularity.desc&vote_count.gte=40&with_genres={tmdb}{extra}&page={page}&api_key={tk}")).await?;
            return Ok(v.get("results").and_then(Value::as_array).into_iter().flatten().filter_map(|r| from_tmdb(r, k)).map(mark).collect());
        }
        let skip = (page - 1).max(0) * 50;
        let enc: String = url::form_urlencoded::byte_serialize(cinemeta.as_bytes()).collect();
        let extra = if skip > 0 { format!("genre={enc}&skip={skip}") } else { format!("genre={enc}") };
        let v = fetch(state, &format!("{CINEMETA}/catalog/{kind}/top/{extra}.json")).await?;
        return Ok(v.get("metas").and_then(Value::as_array).into_iter().flatten().map(from_cinemeta).take(50).collect());
    }
    if !tk.is_empty() {
        let genre_id = genre.and_then(movie_genre_ids);
        let tv_genre = genre.and_then(tv_genre_id);
        if genre.is_some() && key.ends_with("_series") && tv_genre.is_none() {
            return Ok(Vec::new());
        }
        if genre.is_some() && key.ends_with("_movies") && genre_id.is_none() {
            return Ok(Vec::new());
        }
        // Coming soon is by definition not out yet.
        if (video || f.released) && key == "upcoming_movies" {
            return Ok(Vec::new());
        }
        // New shows, released only: the ones that started in the last two months.
        let new_shows = if f.released {
            format!("first_air_date.gte={}&first_air_date.lte={today}", (chrono::Utc::now() - chrono::Duration::days(60)).format("%Y-%m-%d"))
        } else {
            format!("first_air_date.gte={today}")
        };
        let (path, kind) = match key {
            "trending" => ("trending/all/week".to_owned(), "movie"),
            "popular_movies" => (format!("discover/movie?sort_by=popularity.desc{}{on_video}", genre_id.map(|g| format!("&with_genres={}", g.replace('|', "%7C"))).unwrap_or_default()), "movie"),
            "popular_series" => (format!("discover/tv?sort_by=popularity.desc{}{aired}", tv_genre.map(|g| format!("&with_genres={g}")).unwrap_or_default()), "tv"),
            "upcoming_movies" => (format!("discover/movie?sort_by=popularity.desc&primary_release_date.gte={today}"), "movie"),
            "upcoming_series" => (format!("discover/tv?sort_by=popularity.desc&{new_shows}"), "tv"),
            "top_movies" => ("movie/top_rated".to_owned(), "movie"),
            "top_series" => ("tv/top_rated".to_owned(), "tv"),
            _ => anyhow::bail!("no such row"),
        };
        let sep = if path.contains('?') { '&' } else { '?' };
        let v = fetch(state, &format!("{TMDB}/{path}{sep}page={page}&api_key={tk}")).await?;
        let filtered = path.starts_with("discover/movie");
        return Ok(v.get("results").and_then(Value::as_array).into_iter().flatten().filter_map(|r| from_tmdb(r, kind)).map(|i| if filtered { mark(i) } else { i }).collect());
    }
    // Cinemeta: top = popular now, year = this year's, imdbRating = best rated.
    let (kind, catalog) = match key {
        "trending" | "popular_movies" => ("movie", "top"),
        "popular_series" => ("series", "top"),
        "upcoming_movies" => ("movie", "year"),
        "upcoming_series" => ("series", "year"),
        "top_movies" => ("movie", "imdbRating"),
        "top_series" => ("series", "imdbRating"),
        _ => anyhow::bail!("no such row"),
    };
    let mut extra = Vec::new();
    if let Some(g) = genre {
        extra.push(format!("genre={}", url::form_urlencoded::byte_serialize(g.as_bytes()).collect::<String>()));
    } else if catalog == "year" {
        extra.push(format!("genre={}", chrono::Utc::now().format("%Y")));
    }
    let skip = (page - 1).max(0) * 50;
    if skip > 0 {
        extra.push(format!("skip={skip}"));
    }
    let url = if extra.is_empty() { format!("{CINEMETA}/catalog/{kind}/{catalog}.json") } else { format!("{CINEMETA}/catalog/{kind}/{catalog}/{}.json", extra.join("&")) };
    let v = fetch(state, &url).await?;
    let mut items: Vec<DiscoverItem> = v.get("metas").and_then(Value::as_array).into_iter().flatten().map(from_cinemeta).collect();
    // "Trending": movies and shows together.
    if key == "trending" && page == 1 {
        if let Ok(series) = fetch(state, &format!("{CINEMETA}/catalog/series/top.json")).await {
            let shows: Vec<DiscoverItem> = series.get("metas").and_then(Value::as_array).into_iter().flatten().map(from_cinemeta).collect();
            let mut mixed = Vec::new();
            for i in 0..items.len().max(shows.len()) {
                if let Some(m) = items.get(i) {
                    mixed.push(m.clone());
                }
                if let Some(t) = shows.get(i) {
                    mixed.push(t.clone());
                }
            }
            items = mixed;
        }
    }
    Ok(items.into_iter().take(50).collect())
}

/// Library status, requests and blocklist for each item; kids lose blocked ones.
async fn annotate(state: &AppState, user: &User, items: Vec<DiscoverItem>) -> AppResult<Vec<DiscoverItem>> {
    let viewer = crate::family::viewer(state, user).await?;
    let blocked_genres: Vec<String> = if viewer.kid {
        sqlx::query_scalar::<_, String>("SELECT blocked_genres FROM user_rules WHERE user_id = ?").bind(user.id).fetch_optional(&state.db).await?.and_then(|g| serde_json::from_str(&g).ok()).unwrap_or_default()
    } else {
        Vec::new()
    };
    let movies: Vec<i64> = items.iter().filter(|i| i.kind == "movie").filter_map(|i| i.tmdb_id).collect();
    let video = video_dates(state, &movies, Duration::from_secs(3)).await;
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let mut out = Vec::with_capacity(items.len());
    for mut it in items {
        if it.kind == "movie" && let Some(d) = it.tmdb_id.and_then(|t| video.get(&t)) {
            if d.as_str() <= today.as_str() {
                it.on_video = true;
                it.video_date = Some(d.clone());
            }
        }
        if it.name.is_empty() {
            continue;
        }
        // In the catalog?
        let mut title: Option<i64> = None;
        for (k, v) in [("tmdb", it.tmdb_id.map(|x| x.to_string())), ("imdb", it.imdb_id.clone())] {
            if let Some(v) = v {
                if title.is_none() {
                    title = sqlx::query_scalar("SELECT e.title_id FROM external_ids e JOIN titles t ON t.id = e.title_id WHERE e.kind = ? AND e.value = ? AND t.kind = ? LIMIT 1")
                        .bind(k)
                        .bind(&v)
                        .bind(if it.kind == "movie" { "movie" } else { "series" })
                        .fetch_optional(&state.db)
                        .await?;
                }
            }
        }
        it.title_id = title;
        let blocked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM blocklist b WHERE (b.title_id IS NOT NULL AND b.title_id = ?) OR (b.tmdb_id IS NOT NULL AND b.tmdb_id = ? AND b.kind = ?) OR (b.imdb_id IS NOT NULL AND b.imdb_id = ?))",
        )
        .bind(title)
        .bind(it.tmdb_id)
        .bind(&it.kind)
        .bind(&it.imdb_id)
        .fetch_one(&state.db)
        .await?;
        if viewer.kid && (blocked || it.genres.iter().any(|g| blocked_genres.contains(g))) {
            continue;
        }
        it.status = if blocked {
            "blocked".into()
        } else if let Some(t) = title {
            let (files, eps): (i64, i64) = sqlx::query_as(
                "SELECT (SELECT COUNT(DISTINCT COALESCE(f.episode_id, 0)) FROM media_files f WHERE f.title_id = ?1 AND f.present = 1),
                        (SELECT COUNT(*) FROM episodes e WHERE e.title_id = ?1 AND e.season > 0 AND (e.air_date IS NULL OR e.air_date <= date('now')))",
            )
            .bind(t)
            .fetch_one(&state.db)
            .await?;
            if files == 0 {
                String::new()
            } else if it.kind == "series" && files < eps {
                "partial".into()
            } else {
                "available".into()
            }
        } else {
            String::new()
        };
        if it.status.is_empty() {
            let req: Option<String> = sqlx::query_scalar(
                "SELECT status FROM requests WHERE status IN ('pending', 'approved') AND ((title_id IS NOT NULL AND title_id = ?) OR (tmdb_id IS NOT NULL AND tmdb_id = ?) OR (imdb_id IS NOT NULL AND imdb_id = ?)) ORDER BY id DESC LIMIT 1",
            )
            .bind(title)
            .bind(it.tmdb_id)
            .bind(&it.imdb_id)
            .fetch_optional(&state.db)
            .await?;
            it.status = match req.as_deref() {
                Some("pending") => "pending".into(),
                Some(_) => "requested".into(),
                None => String::new(),
            };
        }
        it.allowed = match (&viewer.filter, title) {
            (None, _) => true,
            (Some(f), Some(t)) => sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM titles t WHERE t.id = ? AND {f})")).bind(t).fetch_one(&state.db).await?,
            (Some(_), None) => false,
        };
        it.on_watchlist = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM watchlist w WHERE w.user_id = ? AND ((w.title_id IS NOT NULL AND w.title_id = ?) OR (w.tmdb_id IS NOT NULL AND w.tmdb_id = ? AND w.kind = ?) OR (w.imdb_id IS NOT NULL AND w.imdb_id = ?)))",
        )
        .bind(user.id)
        .bind(title)
        .bind(it.tmdb_id)
        .bind(&it.kind)
        .bind(&it.imdb_id)
        .fetch_one(&state.db)
        .await?;
        out.push(it);
    }
    Ok(out)
}

/// The rows the owner turned on, first page each (plus the person's watchlist).
async fn rows(State(state): State<AppState>, user: User, q: Query<FilterQuery>) -> AppResult<Json<Vec<DiscoverRow>>> {
    crate::family::viewer(&state, &user).await?;
    let f = Filters { video: q.video.unwrap_or(false), released: q.released.unwrap_or(false) };
    let mut out = Vec::new();
    let wl = crate::lists::watchlist_items(&state, user.id).await?;
    if !wl.is_empty() {
        let items = filtered(&state, annotate(&state, &user, wl).await?, f);
        if !items.is_empty() {
            out.push(DiscoverRow { key: "watchlist".into(), title: "Your watchlist".into(), items });
        }
    }
    let jobs: Vec<_> = shown_rows(&state, incognito(&user))
        .into_iter()
        .map(|(k, t)| {
            let state = state.clone();
            let (k, t) = (k.to_string(), t.to_string());
            tokio::spawn(async move { (k.clone(), t, row_items(&state, &k, 1, None, f).await) })
        })
        .collect();
    // A row that isn't ready in a few seconds (its catalog's first fetch
    // of a slow site) is left out this time; its fetch carries on and the
    // row is there on the next visit.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    let mut ready = Vec::new();
    for j in jobs {
        if let Ok(r) = tokio::time::timeout_at(deadline, j).await {
            ready.push(r);
        }
    }
    // Every row's movies' video release dates in one go (annotate then
    // finds them cached instead of waiting row by row).
    let ids: Vec<i64> = ready.iter().filter_map(|r| r.as_ref().ok()).filter_map(|(_, _, r)| r.as_ref().ok()).flat_map(|items| items.iter().take(20)).filter(|i| i.kind == "movie").filter_map(|i| i.tmdb_id).collect();
    video_dates(&state, &ids, Duration::from_secs(3)).await;
    for res in ready {
        match res {
            Ok((key, title, Ok(items))) => {
                let items = filtered(&state, annotate(&state, &user, items.into_iter().take(20).collect()).await?, f);
                if !items.is_empty() {
                    out.push(DiscoverRow { key, title, items });
                }
            }
            Ok((key, _, Err(e))) => tracing::warn!("discover row {key}: {e:#}"),
            Err(_) => {}
        }
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct PageQuery {
    #[serde(default)]
    page: Option<i64>,
    genre: Option<String>,
    /// Only movies out on digital or disc (shows stay).
    #[serde(default)]
    video: Option<bool>,
    /// Only what's out already.
    #[serde(default)]
    released: Option<bool>,
}

#[derive(Deserialize)]
struct FilterQuery {
    #[serde(default)]
    video: Option<bool>,
    #[serde(default)]
    released: Option<bool>,
}

/// The filters, after annotate. On video: movies not out on digital or disc
/// go; shows stay (without a TMDB key nothing is known, so nothing goes).
/// Released only: anything dated after today goes, and TMDB titles with no
/// date at all (announced, not out).
fn filtered(state: &AppState, mut items: Vec<DiscoverItem>, f: Filters) -> Vec<DiscoverItem> {
    if f.video && !tmdb_key(state).is_empty() {
        items.retain(|i| i.kind != "movie" || i.on_video);
    }
    if f.released {
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let this_year = chrono::Datelike::year(&chrono::Utc::now()) as i64;
        items.retain(|i| match &i.release_date {
            Some(d) => d.as_str() <= today.as_str(),
            None => i.on_video || i.year.is_some_and(|y| y < this_year) || (i.year.is_some() && i.tmdb_id.is_none()),
        });
    }
    items
}

/// Lookups of TMDB release dates running now, and how many at once.
static VIDEO_LOOKUPS: LazyLock<Mutex<std::collections::HashSet<i64>>> = LazyLock::new(Default::default);
static VIDEO_PERMITS: LazyLock<tokio::sync::Semaphore> = LazyLock::new(|| tokio::sync::Semaphore::new(8));

/// When these movies first came out on digital or disc (tmdb id → date,
/// possibly a future one), from the cache and else TMDB. A movie with none
/// known (or only a future date) is asked again after a day; one that's out
/// never again. Lookups still running after `wait` carry on in the
/// background and are there next time.
async fn video_dates(state: &AppState, ids: &[i64], wait: Duration) -> HashMap<i64, String> {
    let mut out = HashMap::new();
    let tk = tmdb_key(state);
    if ids.is_empty() || tk.is_empty() {
        return out;
    }
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let json = serde_json::to_string(ids).unwrap_or_default();
    let known: Vec<(i64, Option<String>, bool)> = sqlx::query_as("SELECT tmdb_id, released, checked_at > datetime('now', '-1 day') FROM video_releases WHERE tmdb_id IN (SELECT value FROM json_each(?))")
        .bind(&json)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    let mut missing: Vec<i64> = ids.to_vec();
    missing.sort_unstable();
    missing.dedup();
    for (id, released, fresh) in known {
        if let Some(d) = &released {
            out.insert(id, d.clone());
        }
        if fresh || released.as_deref().is_some_and(|d| d <= today.as_str()) {
            missing.retain(|m| *m != id);
        }
    }
    let mut jobs = Vec::new();
    for id in missing {
        if !VIDEO_LOOKUPS.lock().unwrap().insert(id) {
            continue;
        }
        let (state, tk) = (state.clone(), tk.clone());
        jobs.push(tokio::spawn(async move {
            let res = video_lookup(&state, &tk, id).await;
            VIDEO_LOOKUPS.lock().unwrap().remove(&id);
            match res {
                Ok(d) => d.map(|d| (id, d)),
                Err(e) => {
                    tracing::debug!("discover: release dates of tmdb {id}: {e:#}");
                    None
                }
            }
        }));
    }
    let deadline = tokio::time::Instant::now() + wait;
    for j in jobs {
        if let Ok(Ok(Some((id, d)))) = tokio::time::timeout_at(deadline, j).await {
            out.insert(id, d);
        }
    }
    out
}

/// One movie's earliest digital (4) or physical (5) release in any country.
async fn video_lookup(state: &AppState, tk: &str, id: i64) -> anyhow::Result<Option<String>> {
    let _permit = VIDEO_PERMITS.acquire().await?;
    let v: Value = DIRECT.get(format!("{TMDB}/movie/{id}/release_dates?api_key={tk}")).timeout(Duration::from_secs(20)).send().await?.error_for_status()?.json().await?;
    let date = v
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|c| c.get("release_dates").and_then(Value::as_array).cloned().unwrap_or_default())
        .filter(|r| matches!(r.get("type").and_then(Value::as_i64), Some(4 | 5)))
        .filter_map(|r| r.get("release_date").and_then(Value::as_str).and_then(|d| d.get(..10)).map(str::to_owned))
        .min();
    sqlx::query("INSERT INTO video_releases (tmdb_id, released, checked_at) VALUES (?, ?, datetime('now')) ON CONFLICT (tmdb_id) DO UPDATE SET released = excluded.released, checked_at = excluded.checked_at")
        .bind(id)
        .bind(&date)
        .execute(&state.db)
        .await?;
    Ok(date)
}

async fn row_page(State(state): State<AppState>, user: User, Path(key): Path<String>, q: Query<PageQuery>) -> AppResult<Json<Vec<DiscoverItem>>> {
    if key == "watchlist" {
        let wl = crate::lists::watchlist_items(&state, user.id).await?;
        let f = Filters { video: q.video.unwrap_or(false), released: q.released.unwrap_or(false) };
        return Ok(Json(filtered(&state, annotate(&state, &user, wl).await?, f)));
    }
    if !known_row(&key, incognito(&user)) || (is_erotica(q.genre.as_deref()) && !incognito(&user)) {
        return Err(AppError::NotFound);
    }
    let f = Filters { video: q.video.unwrap_or(false), released: q.released.unwrap_or(false) };
    let items = row_items(&state, &key, q.page.unwrap_or(1).max(1), q.genre.as_deref().filter(|g| !g.is_empty()), f).await.map_err(|e| crate::error::bad(format!("Couldn't load that list: {e:#}")))?;
    Ok(Json(filtered(&state, annotate(&state, &user, items).await?, f)))
}

async fn genres(State(state): State<AppState>, user: User) -> AppResult<Json<Vec<String>>> {
    if !tmdb_key(&state).is_empty() {
        let mut g: Vec<String> = TMDB_GENRES.values().map(|s| s.to_string()).collect();
        g.sort();
        g.dedup();
        if incognito(&user) {
            g.push(EROTICA.1.into());
        }
        return Ok(Json(g));
    }
    let manifest = fetch(&state, &format!("{CINEMETA}/manifest.json")).await.map_err(|e| crate::error::bad(format!("Couldn't load genres: {e:#}")))?;
    let mut out: Vec<String> = manifest
        .get("catalogs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| s(c, "id") == "top")
        .flat_map(|c| c.get("genres").or_else(|| c.get("extra").and_then(|e| e.as_array()).and_then(|e| e.iter().find(|x| s(x, "name") == "genre")).and_then(|x| x.get("options"))).and_then(Value::as_array).cloned().unwrap_or_default())
        .filter_map(|g| g.as_str().map(str::to_owned))
        .collect();
    out.sort();
    out.dedup();
    Ok(Json(out))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
}

/// Search movies and shows everywhere (not just the library).
async fn search(State(state): State<AppState>, user: User, q: Query<SearchQuery>) -> AppResult<Json<Vec<DiscoverItem>>> {
    let term = q.q.trim();
    if term.len() < 2 {
        return Ok(Json(Vec::new()));
    }
    let enc: String = url::form_urlencoded::byte_serialize(term.as_bytes()).collect();
    let tk = tmdb_key(&state);
    let mut items = Vec::new();
    if !tk.is_empty() {
        if let Ok(v) = fetch(&state, &format!("{TMDB}/search/multi?query={enc}&api_key={tk}")).await {
            items.extend(v.get("results").and_then(Value::as_array).into_iter().flatten().filter_map(|r| from_tmdb(r, "movie")));
        }
    } else {
        for kind in ["movie", "series"] {
            if let Ok(v) = fetch(&state, &format!("{CINEMETA}/catalog/{kind}/top/search={enc}.json")).await {
                items.extend(v.get("metas").and_then(Value::as_array).into_iter().flatten().take(20).map(from_cinemeta));
            }
        }
    }
    Ok(Json(annotate(&state, &user, items).await?))
}
