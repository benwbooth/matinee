//! Library endpoints: views, items (movies, series, seasons, episodes),
//! resume, next up, latest, images, favorites and played state. Only what's
//! on the drive shows up (as in Jellyfin).

use super::{grown_up, server_id, Jf, Jid, Params};
use crate::error::{AppError, AppResult};
use crate::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde_json::{json, Value};
use sha2::Digest;
use sqlx::Row;
use std::collections::HashSet;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/userviews", get(views))
        .route("/users/{uid}/views", get(views))
        .route("/items", get(items))
        .route("/users/{uid}/items", get(items))
        .route("/items/latest", get(latest))
        .route("/users/{uid}/items/latest", get(latest))
        .route("/useritems/resume", get(resume))
        .route("/users/{uid}/items/resume", get(resume))
        .route("/items/counts", get(counts))
        .route("/items/filters", get(filters))
        .route("/items/filters2", get(filters2))
        .route("/genres", get(genres))
        .route("/shows/nextup", get(next_up))
        .route("/shows/{id}/seasons", get(seasons))
        .route("/shows/{id}/episodes", get(episodes))
        .route("/search/hints", get(search_hints))
        .route("/items/{id}", get(item))
        .route("/users/{uid}/items/{id}", get(item_for_user))
        .route("/items/{id}/similar", get(super::empty_items))
        .route("/items/{id}/specialfeatures", get(|| async { Json(json!([])) }))
        .route("/users/{uid}/items/{id}/specialfeatures", get(|| async { Json(json!([])) }))
        .route("/items/{id}/localtrailers", get(|| async { Json(json!([])) }))
        .route("/users/{uid}/items/{id}/localtrailers", get(|| async { Json(json!([])) }))
        .route("/items/{id}/intros", get(super::empty_items))
        .route("/users/{uid}/items/{id}/intros", get(super::empty_items))
        .route("/items/{id}/thememedia", get(theme_media))
        .route("/items/{id}/ancestors", get(|| async { Json(json!([])) }))
        .route("/items/{id}/collections", get(super::empty_items))
        .route("/mediasegments/{id}", get(super::empty_items))
        .route("/items/{id}/images/{kind}", get(image).head(image))
        .route("/items/{id}/images/{kind}/{index}", get(image_indexed).head(image_indexed))
        .route("/userfavoriteitems/{id}", post(favorite).delete(unfavorite))
        .route("/users/{uid}/favoriteitems/{id}", post(favorite_u).delete(unfavorite_u))
        .route("/userplayeditems/{id}", post(played).delete(unplayed))
        .route("/users/{uid}/playeditems/{id}", post(played_u).delete(unplayed_u))
        .route("/useritems/{id}/userdata", get(user_data_get).post(user_data_set))
}

// ---------- Building items ----------

pub fn etag(src: &str) -> String {
    tag(src)
}

fn tag(src: &str) -> String {
    hex::encode(&sha2::Sha256::digest(src.as_bytes())[..16])
}

fn ticks(secs: f64) -> i64 {
    (secs * 10_000_000.0) as i64
}

/// Which optional parts a list asked for.
pub struct Fields {
    all: bool,
    set: HashSet<String>,
}

impl Fields {
    pub fn from(p: &Params, single: bool) -> Fields {
        Fields { all: single, set: p.list("fields").into_iter().map(|f| f.to_lowercase()).collect() }
    }
    fn has(&self, f: &str) -> bool {
        self.all || self.set.contains(f)
    }
}

async fn user_data(state: &AppState, uid: i64, title: Option<i64>, episode: Option<i64>, id: &str, runtime_secs: f64) -> AppResult<Value> {
    let row = match (episode, title) {
        (Some(e), _) => sqlx::query("SELECT played, position, play_count, last_played, favorite FROM watch_state WHERE user_id = ? AND episode_id = ?").bind(uid).bind(e).fetch_optional(&state.db).await?,
        (None, Some(t)) => sqlx::query("SELECT played, position, play_count, last_played, favorite FROM watch_state WHERE user_id = ? AND title_id = ?").bind(uid).bind(t).fetch_optional(&state.db).await?,
        _ => None,
    };
    let (played, pos, count, last, fav): (bool, i64, i64, Option<String>, bool) = match row {
        Some(r) => (r.get("played"), r.get("position"), r.get("play_count"), r.get("last_played"), r.get("favorite")),
        None => (false, 0, 0, None, false),
    };
    let mut v = json!({
        "PlaybackPositionTicks": ticks(pos as f64), "PlayCount": count, "IsFavorite": fav, "Played": played,
        "Key": super::dashed(id), "ItemId": id,
    });
    if let Some(l) = last {
        v["LastPlayedDate"] = json!(l);
    }
    if pos > 0 && runtime_secs > 0.0 && !played {
        v["PlayedPercentage"] = json!((pos as f64 / runtime_secs * 100.0).min(100.0));
    }
    Ok(v)
}

fn images(v: &mut Value, poster: Option<&str>, fanart: Option<&str>, logo: Option<&str>, banner: Option<&str>) {
    let mut tags = serde_json::Map::new();
    if let Some(p) = poster {
        tags.insert("Primary".into(), json!(tag(p)));
    }
    if let Some(l) = logo {
        tags.insert("Logo".into(), json!(tag(l)));
    }
    if let Some(b) = banner {
        tags.insert("Banner".into(), json!(tag(b)));
    }
    if let Some(f) = fanart {
        tags.insert("Thumb".into(), json!(tag(f)));
    }
    v["ImageTags"] = Value::Object(tags);
    v["BackdropImageTags"] = json!(fanart.map(|f| vec![tag(f)]).unwrap_or_default());
    v["ImageBlurHashes"] = json!({});
    if poster.is_some() {
        v["PrimaryImageAspectRatio"] = json!(2.0 / 3.0);
    }
}

fn base(state: &AppState, id: &str, name: &str, kind: &str) -> Value {
    json!({
        "Name": name, "ServerId": server_id(state), "Id": id, "Etag": tag(id), "CanDelete": false, "CanDownload": true,
        "Type": kind, "ChannelId": null, "LocationType": "FileSystem", "PlayAccess": "Full", "LockData": false, "LockedFields": [],
        "Taglines": [], "Tags": [], "ExternalUrls": [], "RemoteTrailers": [], "People": [], "Studios": [], "GenreItems": [], "Genres": [],
        "ProviderIds": {}, "LocalTrailerCount": 0, "SpecialFeatureCount": 0,
    })
}

/// Movie or series (or sports) from the catalog.
pub async fn title_dto(state: &AppState, uid: i64, t: i64, f: &Fields) -> AppResult<Value> {
    let r = sqlx::query("SELECT * FROM titles WHERE id = ?").bind(t).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let id = Jid::Title(t).enc();
    let kind: String = r.get("kind");
    let movie = kind == "movie";
    let name: String = r.get("title");
    let mut v = base(state, &id, &name, if movie { "Movie" } else { "Series" });
    v["SortName"] = json!(r.get::<String, _>("sort_title"));
    v["OriginalTitle"] = json!(r.get::<Option<String>, _>("original_title"));
    v["IsFolder"] = json!(!movie);
    v["MediaType"] = json!(if movie { "Video" } else { "Unknown" });
    v["ParentId"] = json!(Jid::View(match kind.as_str() { "movie" => 1, "series" => 2, _ => 3 }).enc());
    if let Some(y) = r.get::<Option<i64>, _>("year") {
        v["ProductionYear"] = json!(y);
    }
    let premiere: Option<String> = if movie { r.get::<Option<String>, _>("in_cinemas").or(r.get("release_digital")) } else { r.get("first_aired") };
    if let Some(p) = premiere {
        v["PremiereDate"] = json!(format!("{}T00:00:00.0000000Z", &p[..p.len().min(10)]));
    }
    v["DateCreated"] = json!(r.get::<String, _>("added_at"));
    v["OfficialRating"] = json!(r.get::<String, _>("certification"));
    v["Overview"] = json!(r.get::<String, _>("overview"));
    if let Some(rating) = r.get::<Option<f64>, _>("rating") {
        v["CommunityRating"] = json!(rating);
    }
    let genres: Vec<String> = serde_json::from_str(&r.get::<String, _>("genres")).unwrap_or_default();
    v["GenreItems"] = json!(genres.iter().map(|g| json!({ "Name": g, "Id": tag(&format!("genre:{g}")) })).collect::<Vec<_>>());
    v["Genres"] = json!(genres);
    let studio: String = r.get("studio");
    if !studio.is_empty() {
        v["Studios"] = json!([{ "Name": studio, "Id": tag(&format!("studio:{studio}")) }]);
    }
    let ids: Vec<(String, String)> = sqlx::query_as("SELECT kind, value FROM external_ids WHERE title_id = ?").bind(t).fetch_all(&state.db).await?;
    let mut provider = serde_json::Map::new();
    for (k, val) in ids {
        let key = match k.as_str() {
            "imdb" => "Imdb",
            "tmdb" => "Tmdb",
            "tvdb" => "Tvdb",
            _ => continue,
        };
        provider.insert(key.into(), json!(val));
    }
    v["ProviderIds"] = Value::Object(provider);
    let (poster, fanart, logo, banner): (Option<String>, Option<String>, Option<String>, Option<String>) = (r.get("poster"), r.get("fanart"), r.get("logo"), r.get("banner"));
    images(&mut v, poster.as_deref(), fanart.as_deref(), logo.as_deref(), banner.as_deref());
    if f.has("people") {
        let people = sqlx::query("SELECT p.id, p.name, p.image, c.role, c.character FROM credits c JOIN people p ON p.id = c.person_id WHERE c.title_id = ? ORDER BY c.ord LIMIT 40")
            .bind(t)
            .fetch_all(&state.db)
            .await?;
        v["People"] = json!(people
            .iter()
            .map(|p| {
                let role: String = p.get("role");
                json!({
                    "Name": p.get::<String, _>("name"), "Id": Jid::Person(p.get("id")).enc(), "Role": p.get::<String, _>("character"),
                    "Type": match role.to_lowercase().as_str() { "director" => "Director", "writer" => "Writer", "producer" => "Producer", _ => "Actor" },
                    "PrimaryImageTag": p.get::<Option<String>, _>("image").map(|i| tag(&i)),
                })
            })
            .collect::<Vec<_>>());
    }
    let runtime_min: i64 = r.get("runtime");
    if movie {
        let file = sqlx::query("SELECT id, size, path, duration_secs FROM media_files WHERE title_id = ? AND episode_id IS NULL AND present = 1 ORDER BY size DESC LIMIT 1").bind(t).fetch_optional(&state.db).await?;
        let secs = file.as_ref().and_then(|f| f.get::<Option<f64>, _>("duration_secs")).unwrap_or(runtime_min as f64 * 60.0);
        v["RunTimeTicks"] = json!(ticks(secs));
        v["VideoType"] = json!("VideoFile");
        if let Some(fr) = &file {
            let path: String = fr.get("path");
            v["Path"] = json!(path);
            v["Container"] = json!(path.rsplit('.').next().unwrap_or("mkv"));
            if f.has("mediasources") || f.has("mediastreams") {
                if let Ok(ms) = super::play::media_source(state, fr.get("id"), &id).await {
                    v["MediaStreams"] = ms["MediaStreams"].clone();
                    v["MediaSources"] = json!([ms]);
                }
            }
        }
        v["UserData"] = user_data(state, uid, Some(t), None, &id, secs).await?;
    } else {
        v["Status"] = json!(match r.get::<String, _>("status").to_lowercase().as_str() { "ended" => "Ended", _ => "Continuing" });
        if let Some(e) = r.get::<Option<String>, _>("last_aired") {
            v["EndDate"] = json!(format!("{}T00:00:00.0000000Z", &e[..e.len().min(10)]));
        }
        v["RunTimeTicks"] = json!(ticks(runtime_min as f64 * 60.0));
        let (eps, unplayed, seasons): (i64, i64, i64) = sqlx::query_as(
            "SELECT COUNT(*),
                    SUM(CASE WHEN NOT EXISTS (SELECT 1 FROM watch_state w WHERE w.user_id = ? AND w.episode_id = e.id AND w.played = 1) THEN 1 ELSE 0 END),
                    COUNT(DISTINCT e.season)
             FROM episodes e WHERE e.title_id = ? AND EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e.id AND f.present = 1)",
        )
        .bind(uid)
        .bind(t)
        .fetch_one(&state.db)
        .await
        .map(|(a, b, c): (i64, Option<i64>, i64)| (a, b.unwrap_or(0), c))?;
        v["ChildCount"] = json!(seasons);
        v["RecursiveItemCount"] = json!(eps);
        let mut ud = user_data(state, uid, Some(t), None, &id, 0.0).await?;
        ud["UnplayedItemCount"] = json!(unplayed);
        ud["Played"] = json!(eps > 0 && unplayed == 0);
        v["UserData"] = ud;
    }
    Ok(v)
}

async fn series_bits(state: &AppState, t: i64) -> AppResult<(String, Option<String>, Option<String>)> {
    let r = sqlx::query("SELECT title, poster, fanart FROM titles WHERE id = ?").bind(t).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    Ok((r.get("title"), r.get("poster"), r.get("fanart")))
}

fn season_name(n: i64, kind_sports: bool) -> String {
    if n == 0 { "Specials".into() } else if kind_sports { n.to_string() } else { format!("Season {n}") }
}

pub async fn season_dto(state: &AppState, uid: i64, t: i64, s: i64) -> AppResult<Value> {
    let (series, poster, fanart) = series_bits(state, t).await?;
    let sports: bool = sqlx::query_scalar("SELECT kind = 'sports' FROM titles WHERE id = ?").bind(t).fetch_one(&state.db).await?;
    let id = Jid::Season(t, s).enc();
    let mut v = base(state, &id, &season_name(s, sports), "Season");
    v["IndexNumber"] = json!(s);
    v["IsFolder"] = json!(true);
    v["MediaType"] = json!("Unknown");
    v["SeriesName"] = json!(series);
    v["SeriesId"] = json!(Jid::Title(t).enc());
    v["ParentId"] = json!(Jid::Title(t).enc());
    images(&mut v, poster.as_deref(), None, None, None);
    if let Some(p) = &poster {
        v["SeriesPrimaryImageTag"] = json!(tag(p));
    }
    if let Some(f) = &fanart {
        v["ParentBackdropItemId"] = json!(Jid::Title(t).enc());
        v["ParentBackdropImageTags"] = json!([tag(f)]);
    }
    let (eps, unplayed): (i64, Option<i64>) = sqlx::query_as(
        "SELECT COUNT(*), SUM(CASE WHEN NOT EXISTS (SELECT 1 FROM watch_state w WHERE w.user_id = ? AND w.episode_id = e.id AND w.played = 1) THEN 1 ELSE 0 END)
         FROM episodes e WHERE e.title_id = ? AND e.season = ? AND EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e.id AND f.present = 1)",
    )
    .bind(uid)
    .bind(t)
    .bind(s)
    .fetch_one(&state.db)
    .await?;
    v["ChildCount"] = json!(eps);
    v["UserData"] = json!({ "PlaybackPositionTicks": 0, "PlayCount": 0, "IsFavorite": false, "Played": eps > 0 && unplayed == Some(0), "UnplayedItemCount": unplayed.unwrap_or(0), "Key": super::dashed(&id), "ItemId": id });
    Ok(v)
}

pub async fn episode_dto(state: &AppState, uid: i64, e: i64, f: &Fields) -> AppResult<Value> {
    let r = sqlx::query("SELECT * FROM episodes WHERE id = ?").bind(e).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let t: i64 = r.get("title_id");
    let s: i64 = r.get("season");
    let (series, poster, fanart) = series_bits(state, t).await?;
    let sports: bool = sqlx::query_scalar("SELECT kind = 'sports' FROM titles WHERE id = ?").bind(t).fetch_one(&state.db).await?;
    let id = Jid::Episode(e).enc();
    let mut v = base(state, &id, &r.get::<String, _>("name"), "Episode");
    v["IndexNumber"] = json!(r.get::<i64, _>("number"));
    v["ParentIndexNumber"] = json!(s);
    v["IsFolder"] = json!(false);
    v["MediaType"] = json!("Video");
    v["VideoType"] = json!("VideoFile");
    v["SeriesName"] = json!(series);
    v["SeriesId"] = json!(Jid::Title(t).enc());
    v["SeasonId"] = json!(Jid::Season(t, s).enc());
    v["SeasonName"] = json!(season_name(s, sports));
    v["ParentId"] = json!(Jid::Season(t, s).enc());
    v["Overview"] = json!(r.get::<String, _>("overview"));
    if let Some(a) = r.get::<Option<String>, _>("air_date") {
        v["PremiereDate"] = json!(format!("{}T00:00:00.0000000Z", &a[..a.len().min(10)]));
        v["ProductionYear"] = a.get(..4).and_then(|y| y.parse::<i64>().ok()).map(|y| json!(y)).unwrap_or(Value::Null);
    }
    // No episode stills in the catalog: the series artwork stands in.
    images(&mut v, None, None, None, None);
    if let Some(p) = &poster {
        v["SeriesPrimaryImageTag"] = json!(tag(p));
    }
    if let Some(fa) = &fanart {
        v["ParentBackdropItemId"] = json!(Jid::Title(t).enc());
        v["ParentBackdropImageTags"] = json!([tag(fa)]);
        v["ParentThumbItemId"] = json!(Jid::Title(t).enc());
        v["ParentThumbImageTag"] = json!(tag(fa));
        v["ImageTags"] = json!({ "Primary": tag(fa) });
        v["PrimaryImageAspectRatio"] = json!(16.0 / 9.0);
    }
    let file = sqlx::query("SELECT id, size, path, duration_secs FROM media_files WHERE episode_id = ? AND present = 1 ORDER BY size DESC LIMIT 1").bind(e).fetch_optional(&state.db).await?;
    let runtime: i64 = r.get("runtime");
    let secs = file.as_ref().and_then(|f| f.get::<Option<f64>, _>("duration_secs")).unwrap_or(runtime as f64 * 60.0);
    v["RunTimeTicks"] = json!(ticks(secs));
    if let Some(fr) = &file {
        let path: String = fr.get("path");
        v["Path"] = json!(path);
        v["Container"] = json!(path.rsplit('.').next().unwrap_or("mkv"));
        if f.has("mediasources") || f.has("mediastreams") {
            if let Ok(ms) = super::play::media_source(state, fr.get("id"), &id).await {
                v["MediaStreams"] = ms["MediaStreams"].clone();
                v["MediaSources"] = json!([ms]);
            }
        }
    } else {
        v["LocationType"] = json!("Virtual");
    }
    v["UserData"] = user_data(state, uid, None, Some(e), &id, secs).await?;
    Ok(v)
}

fn view_dto(state: &AppState, v: i64) -> Value {
    let (name, ctype) = match v {
        1 => ("Movies", "movies"),
        2 => ("Shows", "tvshows"),
        _ => ("Sports", "tvshows"),
    };
    let id = Jid::View(v).enc();
    let mut d = base(state, &id, name, "CollectionFolder");
    d["CollectionType"] = json!(ctype);
    d["IsFolder"] = json!(true);
    d["SortName"] = json!(name.to_lowercase());
    d["DisplayPreferencesId"] = json!(id);
    d["MediaType"] = json!("Unknown");
    d["ImageTags"] = json!({});
    d["BackdropImageTags"] = json!([]);
    d["UserData"] = json!({ "PlaybackPositionTicks": 0, "PlayCount": 0, "IsFavorite": false, "Played": false, "Key": super::dashed(&id), "ItemId": id });
    d
}

pub async fn dto(state: &AppState, uid: i64, id: Jid, f: &Fields) -> AppResult<Value> {
    match id {
        Jid::Title(t) => title_dto(state, uid, t, f).await,
        Jid::Season(t, s) => season_dto(state, uid, t, s).await,
        Jid::Episode(e) => episode_dto(state, uid, e, f).await,
        Jid::View(v) => Ok(view_dto(state, v)),
        Jid::File(file) => {
            let (t, e): (Option<i64>, Option<i64>) = sqlx::query_as("SELECT title_id, episode_id FROM media_files WHERE id = ?").bind(file).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
            match (e, t) {
                (Some(e), _) => episode_dto(state, uid, e, f).await,
                (None, Some(t)) => title_dto(state, uid, t, f).await,
                _ => Err(AppError::NotFound),
            }
        }
        _ => Err(AppError::NotFound),
    }
}

fn wrap(items: Vec<Value>, total: i64, start: i64) -> Json<Value> {
    Json(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start }))
}

// ---------- Endpoints ----------

async fn views(State(state): State<AppState>, jf: Jf) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let mut out = Vec::new();
    for (v, kind) in [(1, "movie"), (2, "series"), (3, "sports")] {
        let any: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM titles t WHERE t.kind = ? AND EXISTS (SELECT 1 FROM media_files f WHERE f.title_id = t.id AND f.present = 1))").bind(kind).fetch_one(&state.db).await?;
        if any {
            out.push(view_dto(&state, v));
        }
    }
    let n = out.len() as i64;
    Ok(wrap(out, n, 0))
}

/// Titles with something on the drive, filtered and sorted as asked.
async fn title_ids(state: &AppState, uid: i64, p: &Params, kinds: &[&str]) -> AppResult<(Vec<i64>, i64)> {
    let mut sql = String::from("SELECT t.id FROM titles t WHERE EXISTS (SELECT 1 FROM media_files f WHERE f.title_id = t.id AND f.present = 1)");
    let mut binds: Vec<String> = Vec::new();
    sql.push_str(&format!(" AND t.kind IN ({})", kinds.iter().map(|_| "?").collect::<Vec<_>>().join(",")));
    binds.extend(kinds.iter().map(|k| k.to_string()));
    if let Some(q) = p.get("searchterm").or(p.get("namestartswith")) {
        sql.push_str(" AND t.title LIKE ?");
        binds.push(if p.get("namestartswith").is_some() { format!("{q}%") } else { format!("%{q}%") });
    }
    for g in p.list("genres") {
        sql.push_str(" AND EXISTS (SELECT 1 FROM json_each(t.genres) WHERE value = ?)");
        binds.push(g);
    }
    let years = p.list("years");
    if !years.is_empty() {
        sql.push_str(&format!(" AND t.year IN ({})", years.iter().map(|_| "?").collect::<Vec<_>>().join(",")));
        binds.extend(years);
    }
    let filters: Vec<String> = p.list("filters").into_iter().map(|f| f.to_lowercase()).collect();
    let fav = filters.contains(&"isfavorite".to_owned()) || p.flag("isfavorite") == Some(true);
    if fav {
        sql.push_str(&format!(" AND EXISTS (SELECT 1 FROM watch_state w WHERE w.user_id = {uid} AND w.title_id = t.id AND w.favorite = 1)"));
    }
    let played_movie = format!("EXISTS (SELECT 1 FROM watch_state w WHERE w.user_id = {uid} AND w.title_id = t.id AND w.played = 1)");
    if filters.contains(&"isplayed".to_owned()) || p.flag("isplayed") == Some(true) {
        sql.push_str(&format!(" AND {played_movie}"));
    }
    if filters.contains(&"isunplayed".to_owned()) || p.flag("isplayed") == Some(false) {
        sql.push_str(&format!(" AND NOT {played_movie}"));
    }
    if filters.contains(&"isresumable".to_owned()) {
        sql.push_str(&format!(" AND EXISTS (SELECT 1 FROM watch_state w WHERE w.user_id = {uid} AND w.title_id = t.id AND w.played = 0 AND w.position > 0)"));
    }
    let ids_filter: Vec<i64> = p.list("ids").iter().filter_map(|i| match Jid::parse(i) { Some(Jid::Title(t)) => Some(t), _ => None }).collect();
    if !p.list("ids").is_empty() {
        sql.push_str(&format!(" AND t.id IN ({})", if ids_filter.is_empty() { "-1".into() } else { ids_filter.iter().map(i64::to_string).collect::<Vec<_>>().join(",") }));
    }
    let desc = p.get("sortorder").is_some_and(|o| o.to_lowercase().starts_with("desc"));
    let sort = p.list("sortby").first().map(|s| s.to_lowercase()).unwrap_or_else(|| "sortname".into());
    let col = match sort.as_str() {
        "datecreated" => "t.added_at",
        "premieredate" | "productionyear" => "COALESCE(t.year, 0)",
        "communityrating" | "criticrating" => "COALESCE(t.rating, 0)",
        "random" => "random()",
        "runtime" => "t.runtime",
        "dateplayed" | "dateplayed,sortname" => "COALESCE((SELECT MAX(w.last_played) FROM watch_state w WHERE w.user_id = ? AND (w.title_id = t.id OR w.episode_id IN (SELECT id FROM episodes WHERE title_id = t.id))), '')",
        "datelastcontentadded" => "COALESCE((SELECT MAX(f.added_at) FROM media_files f WHERE f.title_id = t.id), '')",
        _ => "t.sort_title",
    };
    let count_sql = format!("SELECT COUNT(*) FROM ({sql})");
    let mut cq = sqlx::query_scalar::<_, i64>(&count_sql);
    for b in &binds {
        cq = cq.bind(b);
    }
    let total = cq.fetch_one(&state.db).await?;
    if col.contains("w.user_id = ?") {
        sql.push_str(&format!(" ORDER BY {} {}", col.replace("w.user_id = ?", &format!("w.user_id = {uid}")), if desc { "DESC" } else { "ASC" }));
    } else {
        sql.push_str(&format!(" ORDER BY {col} {}, t.sort_title", if desc { "DESC" } else { "ASC" }));
    }
    let start = p.num("startindex").unwrap_or(0).max(0);
    let limit = p.num("limit").unwrap_or(10_000).clamp(0, 10_000);
    sql.push_str(&format!(" LIMIT {limit} OFFSET {start}"));
    let mut q = sqlx::query_scalar::<_, i64>(&sql);
    for b in &binds {
        q = q.bind(b);
    }
    Ok((q.fetch_all(&state.db).await?, total))
}

async fn items(State(state): State<AppState>, jf: Jf, p: Params) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let uid = jf.user.id;
    let f = Fields::from(&p, false);
    let types: Vec<String> = p.list("includeitemtypes").into_iter().map(|t| t.to_lowercase()).collect();
    let parent = p.get("parentid").and_then(Jid::parse);
    let start = p.num("startindex").unwrap_or(0);
    // Specific ids.
    if p.get("ids").is_some() && parent.is_none() && types.is_empty() {
        let mut out = Vec::new();
        for i in p.list("ids") {
            if let Some(j) = Jid::parse(&i) {
                if let Ok(v) = dto(&state, uid, j, &f).await {
                    out.push(v);
                }
            }
        }
        let n = out.len() as i64;
        return Ok(wrap(out, n, 0));
    }
    match parent {
        Some(Jid::Title(t)) => return seasons_or_episodes(&state, uid, t, None, &p, &f).await,
        Some(Jid::Season(t, s)) => return seasons_or_episodes(&state, uid, t, Some(s), &p, &f).await,
        _ => {}
    }
    // Episodes across the library (e.g. "latest episodes", favorites).
    if types.len() == 1 && types[0] == "episode" {
        let fav = p.list("filters").iter().any(|x| x.eq_ignore_ascii_case("isfavorite"));
        let rows: Vec<i64> = sqlx::query_scalar(&format!(
            "SELECT e.id FROM episodes e WHERE EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e.id AND f.present = 1) {}
             ORDER BY (SELECT MAX(f.added_at) FROM media_files f WHERE f.episode_id = e.id) DESC LIMIT {} OFFSET {}",
            if fav { format!("AND EXISTS (SELECT 1 FROM watch_state w WHERE w.user_id = {uid} AND w.episode_id = e.id AND w.favorite = 1)") } else { String::new() },
            p.num("limit").unwrap_or(100).clamp(0, 500),
            start.max(0)
        ))
        .fetch_all(&state.db)
        .await?;
        let mut out = Vec::new();
        for e in &rows {
            out.push(episode_dto(&state, uid, *e, &f).await?);
        }
        let n = out.len() as i64;
        return Ok(wrap(out, n, start));
    }
    let kinds: Vec<&str> = match parent {
        Some(Jid::View(1)) => vec!["movie"],
        Some(Jid::View(2)) => vec!["series"],
        Some(Jid::View(3)) => vec!["sports"],
        _ => {
            let mut k = Vec::new();
            if types.is_empty() || types.iter().any(|t| t == "movie") {
                k.push("movie");
            }
            if types.is_empty() || types.iter().any(|t| t == "series") {
                k.extend(["series", "sports"]);
            }
            if k.is_empty() {
                return Ok(wrap(Vec::new(), 0, start));
            }
            k
        }
    };
    let (ids, total) = title_ids(&state, uid, &p, &kinds).await?;
    let mut out = Vec::with_capacity(ids.len());
    for t in ids {
        out.push(title_dto(&state, uid, t, &f).await?);
    }
    Ok(wrap(out, total, start))
}

async fn seasons_or_episodes(state: &AppState, uid: i64, t: i64, season: Option<i64>, p: &Params, f: &Fields) -> AppResult<Json<Value>> {
    let want_episodes = season.is_some() || p.list("includeitemtypes").iter().any(|x| x.eq_ignore_ascii_case("episode")) || p.flag("recursive") == Some(true);
    if !want_episodes {
        return season_list(state, uid, t).await;
    }
    episode_list(state, uid, t, season, p, f).await
}

async fn season_list(state: &AppState, uid: i64, t: i64) -> AppResult<Json<Value>> {
    let seasons: Vec<i64> = sqlx::query_scalar("SELECT DISTINCT e.season FROM episodes e WHERE e.title_id = ? AND EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e.id AND f.present = 1) ORDER BY e.season = 0, e.season")
        .bind(t)
        .fetch_all(&state.db)
        .await?;
    let mut out = Vec::new();
    for s in seasons {
        out.push(season_dto(state, uid, t, s).await?);
    }
    let n = out.len() as i64;
    Ok(wrap(out, n, 0))
}

async fn episode_list(state: &AppState, uid: i64, t: i64, season: Option<i64>, p: &Params, f: &Fields) -> AppResult<Json<Value>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT e.id FROM episodes e WHERE e.title_id = ? AND (? IS NULL OR e.season = ?) AND EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e.id AND f.present = 1)
         ORDER BY e.season = 0, e.season, e.number",
    )
    .bind(t)
    .bind(season)
    .bind(season)
    .fetch_all(&state.db)
    .await?;
    let start = p.num("startindex").unwrap_or(0).max(0) as usize;
    let limit = p.num("limit").unwrap_or(10_000).max(0) as usize;
    let total = rows.len() as i64;
    // "Start at this episode" (the app's Play button on a series).
    let begin = match p.get("startitemid").and_then(Jid::parse) {
        Some(Jid::Episode(e)) => rows.iter().position(|x| *x == e).unwrap_or(0),
        _ => start,
    };
    let mut out = Vec::new();
    for e in rows.iter().skip(begin).take(limit) {
        out.push(episode_dto(state, uid, *e, f).await?);
    }
    Ok(wrap(out, total, begin as i64))
}

async fn seasons(State(state): State<AppState>, jf: Jf, Path(id): Path<String>) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    match Jid::parse(&id) {
        Some(Jid::Title(t)) => season_list(&state, jf.user.id, t).await,
        _ => Err(AppError::NotFound),
    }
}

async fn episodes(State(state): State<AppState>, jf: Jf, Path(id): Path<String>, p: Params) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let Some(Jid::Title(t)) = Jid::parse(&id) else { return Err(AppError::NotFound) };
    let season = match p.get("seasonid").and_then(Jid::parse) {
        Some(Jid::Season(_, s)) => Some(s),
        _ => p.num("season"),
    };
    let f = Fields::from(&p, false);
    episode_list(&state, jf.user.id, t, season, &p, &f).await
}

async fn item(State(state): State<AppState>, jf: Jf, Path(id): Path<String>, p: Params) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let j = Jid::parse(&id).ok_or(AppError::NotFound)?;
    Ok(Json(dto(&state, jf.user.id, j, &Fields::from(&p, true)).await?))
}

async fn item_for_user(State(state): State<AppState>, jf: Jf, Path((_uid, id)): Path<(String, String)>, p: Params) -> AppResult<Json<Value>> {
    item(State(state), jf, Path(id), p).await
}

async fn latest(State(state): State<AppState>, jf: Jf, p: Params) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let uid = jf.user.id;
    let limit = p.num("limit").unwrap_or(16).clamp(1, 100);
    let kinds: &[&str] = match p.get("parentid").and_then(Jid::parse) {
        Some(Jid::View(1)) => &["movie"],
        Some(Jid::View(2)) => &["series"],
        Some(Jid::View(3)) => &["sports"],
        _ => &["movie", "series", "sports"],
    };
    let sql = format!(
        "SELECT t.id FROM titles t WHERE t.kind IN ({}) AND EXISTS (SELECT 1 FROM media_files f WHERE f.title_id = t.id AND f.present = 1)
         ORDER BY (SELECT MAX(f.added_at) FROM media_files f WHERE f.title_id = t.id) DESC LIMIT {limit}",
        kinds.iter().map(|k| format!("'{k}'")).collect::<Vec<_>>().join(",")
    );
    let ids: Vec<i64> = sqlx::query_scalar(&sql).fetch_all(&state.db).await?;
    let f = Fields::from(&p, false);
    let mut out = Vec::new();
    for t in ids {
        out.push(title_dto(&state, uid, t, &f).await?);
    }
    Ok(Json(json!(out)))
}

async fn resume(State(state): State<AppState>, jf: Jf, p: Params) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let media: Vec<String> = p.list("mediatypes").into_iter().map(|m| m.to_lowercase()).collect();
    if !media.is_empty() && !media.iter().any(|m| m == "video") {
        return Ok(wrap(Vec::new(), 0, 0));
    }
    let uid = jf.user.id;
    let limit = p.num("limit").unwrap_or(12).clamp(1, 100);
    let rows = sqlx::query(
        "SELECT w.title_id, w.episode_id FROM watch_state w WHERE w.user_id = ? AND w.played = 0 AND w.position > 0
           AND EXISTS (SELECT 1 FROM media_files f WHERE f.present = 1 AND (f.episode_id = w.episode_id OR (w.episode_id IS NULL AND f.title_id = w.title_id AND f.episode_id IS NULL)))
         ORDER BY w.last_played DESC LIMIT ?",
    )
    .bind(uid)
    .bind(limit)
    .fetch_all(&state.db)
    .await?;
    let f = Fields::from(&p, false);
    let mut out = Vec::new();
    for r in rows {
        let v = match (r.get::<Option<i64>, _>("episode_id"), r.get::<Option<i64>, _>("title_id")) {
            (Some(e), _) => episode_dto(&state, uid, e, &f).await,
            (None, Some(t)) => title_dto(&state, uid, t, &f).await,
            _ => continue,
        };
        if let Ok(v) = v {
            out.push(v);
        }
    }
    let n = out.len() as i64;
    Ok(wrap(out, n, 0))
}

async fn next_up(State(state): State<AppState>, jf: Jf, p: Params) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let uid = jf.user.id;
    let limit = p.num("limit").unwrap_or(24).clamp(1, 100);
    let series = match p.get("seriesid").and_then(Jid::parse) {
        Some(Jid::Title(t)) => Some(t),
        _ => None,
    };
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT (SELECT e2.id FROM episodes e2 WHERE e2.title_id = l.title_id AND e2.season > 0 AND e2.season * 10000 + e2.number > l.last
                   AND EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e2.id AND f.present = 1)
                   AND NOT EXISTS (SELECT 1 FROM watch_state w2 WHERE w2.user_id = ? AND w2.episode_id = e2.id AND w2.played = 1)
                 ORDER BY e2.season, e2.number LIMIT 1) AS next
         FROM (SELECT e.title_id, MAX(e.season * 10000 + e.number) AS last, MAX(w.last_played) AS lp
               FROM watch_state w JOIN episodes e ON e.id = w.episode_id
               WHERE w.user_id = ? AND w.played = 1 AND e.season > 0 AND (? IS NULL OR e.title_id = ?) GROUP BY e.title_id) l
         WHERE next IS NOT NULL ORDER BY l.lp DESC LIMIT ?",
    )
    .bind(uid)
    .bind(uid)
    .bind(series)
    .bind(series)
    .bind(limit)
    .fetch_all(&state.db)
    .await?;
    let f = Fields::from(&p, false);
    let mut out = Vec::new();
    for e in rows {
        out.push(episode_dto(&state, uid, e, &f).await?);
    }
    let n = out.len() as i64;
    Ok(wrap(out, n, 0))
}

async fn counts(State(state): State<AppState>, jf: Jf) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let (m, s, e): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM titles t WHERE t.kind = 'movie' AND EXISTS (SELECT 1 FROM media_files f WHERE f.title_id = t.id AND f.present = 1)),
                (SELECT COUNT(*) FROM titles t WHERE t.kind != 'movie' AND EXISTS (SELECT 1 FROM media_files f WHERE f.title_id = t.id AND f.present = 1)),
                (SELECT COUNT(DISTINCT episode_id) FROM media_files WHERE present = 1 AND episode_id IS NOT NULL)",
    )
    .fetch_one(&state.db)
    .await?;
    Ok(Json(json!({ "MovieCount": m, "SeriesCount": s, "EpisodeCount": e, "ArtistCount": 0, "ProgramCount": 0, "TrailerCount": 0, "SongCount": 0, "AlbumCount": 0, "MusicVideoCount": 0, "BoxSetCount": 0, "BookCount": 0, "ItemCount": m + s + e })))
}

async fn all_genres(state: &AppState) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT DISTINCT j.value FROM titles t, json_each(t.genres) j WHERE EXISTS (SELECT 1 FROM media_files f WHERE f.title_id = t.id AND f.present = 1) ORDER BY j.value").fetch_all(&state.db).await?)
}

async fn filters(State(state): State<AppState>, jf: Jf) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let years: Vec<i64> = sqlx::query_scalar("SELECT DISTINCT year FROM titles WHERE year IS NOT NULL ORDER BY year DESC").fetch_all(&state.db).await?;
    let ratings: Vec<String> = sqlx::query_scalar("SELECT DISTINCT certification FROM titles WHERE certification != '' ORDER BY certification").fetch_all(&state.db).await?;
    Ok(Json(json!({ "Genres": all_genres(&state).await?, "Tags": [], "OfficialRatings": ratings, "Years": years })))
}

async fn filters2(State(state): State<AppState>, jf: Jf) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let g: Vec<Value> = all_genres(&state).await?.into_iter().map(|g| json!({ "Name": g, "Id": tag(&format!("genre:{g}")) })).collect();
    Ok(Json(json!({ "Genres": g, "Tags": [] })))
}

async fn genres(State(state): State<AppState>, jf: Jf) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let items: Vec<Value> = all_genres(&state)
        .await?
        .into_iter()
        .map(|g| {
            let id = tag(&format!("genre:{g}"));
            json!({ "Name": g, "ServerId": server_id(&state), "Id": id, "Type": "Genre", "IsFolder": false, "ImageTags": {}, "BackdropImageTags": [], "LocationType": "FileSystem", "MediaType": "Unknown" })
        })
        .collect();
    let n = items.len() as i64;
    Ok(wrap(items, n, 0))
}

async fn search_hints(State(state): State<AppState>, jf: Jf, p: Params) -> AppResult<Json<Value>> {
    grown_up(&jf)?;
    let term = p.get("searchterm").unwrap_or("").to_owned();
    let rows = sqlx::query("SELECT id, kind, title, year, poster FROM titles t WHERE title LIKE ? AND EXISTS (SELECT 1 FROM media_files f WHERE f.title_id = t.id AND f.present = 1) ORDER BY sort_title LIMIT 30")
        .bind(format!("%{term}%"))
        .fetch_all(&state.db)
        .await?;
    let hints: Vec<Value> = rows
        .iter()
        .map(|r| {
            let id = Jid::Title(r.get("id")).enc();
            let kind: String = r.get("kind");
            json!({
                "ItemId": id, "Id": id, "Name": r.get::<String, _>("title"), "ProductionYear": r.get::<Option<i64>, _>("year"),
                "Type": if kind == "movie" { "Movie" } else { "Series" }, "IsFolder": kind != "movie", "MediaType": if kind == "movie" { "Video" } else { "Unknown" },
                "PrimaryImageTag": r.get::<Option<String>, _>("poster").map(|p| tag(&p)),
            })
        })
        .collect();
    let n = hints.len();
    Ok(Json(json!({ "SearchHints": hints, "TotalRecordCount": n })))
}

async fn theme_media() -> Json<Value> {
    let empty = json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0, "OwnerId": "00000000000000000000000000000000" });
    Json(json!({ "ThemeVideosResult": empty, "ThemeSongsResult": empty, "SoundtrackSongsResult": empty }))
}

// ---------- Images ----------

async fn image_src(state: &AppState, id: Jid, kind: &str) -> AppResult<String> {
    let kind = kind.to_lowercase();
    let pick = |r: &sqlx::sqlite::SqliteRow| -> Option<String> {
        match kind.as_str() {
            "backdrop" | "thumb" => r.get::<Option<String>, _>("fanart").or(r.get("poster")),
            "logo" => r.get("logo"),
            "banner" => r.get::<Option<String>, _>("banner").or(r.get("fanart")),
            _ => r.get::<Option<String>, _>("poster").or(r.get("fanart")),
        }
    };
    let title = match id {
        Jid::Title(t) | Jid::Season(t, _) => t,
        Jid::Episode(e) => {
            // Episodes have no stills: the series backdrop.
            let t: i64 = sqlx::query_scalar("SELECT title_id FROM episodes WHERE id = ?").bind(e).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
            let r = sqlx::query("SELECT poster, fanart, logo, banner FROM titles WHERE id = ?").bind(t).fetch_one(&state.db).await?;
            return r.get::<Option<String>, _>("fanart").or(r.get("poster")).ok_or(AppError::NotFound);
        }
        Jid::Person(p) => return sqlx::query_scalar::<_, Option<String>>("SELECT image FROM people WHERE id = ?").bind(p).fetch_optional(&state.db).await?.flatten().ok_or(AppError::NotFound),
        _ => return Err(AppError::NotFound),
    };
    let r = sqlx::query("SELECT poster, fanart, logo, banner FROM titles WHERE id = ?").bind(title).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    pick(&r).ok_or(AppError::NotFound)
}

async fn image(State(state): State<AppState>, Path((id, kind)): Path<(String, String)>, p: Params) -> AppResult<Response> {
    // Images load without a token in Jellyfin (they're requested by <img> tags).
    let j = Jid::parse(&id).ok_or(AppError::NotFound)?;
    let src = image_src(&state, j, &kind).await?;
    let w = p.num("maxwidth").or(p.num("fillwidth")).or(p.num("width")).unwrap_or(0).max(0) as u32;
    let w = if w == 0 { p.num("maxheight").or(p.num("fillheight")).map(|h| (h as u32) * 2 / 3).unwrap_or(780) } else { w };
    crate::library::images::serve(&state, &src, w).await
}

async fn image_indexed(State(state): State<AppState>, Path((id, kind, _index)): Path<(String, String, String)>, p: Params) -> AppResult<Response> {
    image(State(state), Path((id, kind)), p).await
}

// ---------- Favorites, played ----------

fn split(id: Jid) -> AppResult<(Option<i64>, Option<i64>)> {
    match id {
        Jid::Title(t) => Ok((Some(t), None)),
        Jid::Episode(e) => Ok((None, Some(e))),
        _ => Err(AppError::NotFound),
    }
}

async fn set_state(state: &AppState, uid: i64, id: &str, col: &str, on: bool) -> AppResult<Json<Value>> {
    let j = Jid::parse(id).ok_or(AppError::NotFound)?;
    // A season or series marked played/unplayed: every episode on the drive.
    if col == "played" {
        let eps: Vec<i64> = match j {
            Jid::Season(t, s) => sqlx::query_scalar("SELECT e.id FROM episodes e WHERE e.title_id = ? AND e.season = ? AND EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e.id AND f.present = 1)").bind(t).bind(s).fetch_all(&state.db).await?,
            Jid::Title(t) => sqlx::query_scalar("SELECT e.id FROM episodes e WHERE e.title_id = ? AND EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e.id AND f.present = 1)").bind(t).fetch_all(&state.db).await?,
            _ => Vec::new(),
        };
        for e in eps {
            mark(state, uid, None, Some(e), "played", on).await?;
        }
        if matches!(j, Jid::Season(..)) {
            return Ok(Json(json!({ "Played": on, "Key": super::dashed(id), "ItemId": id })));
        }
    }
    let (t, e) = split(j)?;
    mark(state, uid, t, e, col, on).await?;
    Ok(Json(user_data(state, uid, t, e, id, 0.0).await?))
}

async fn mark(state: &AppState, uid: i64, t: Option<i64>, e: Option<i64>, col: &str, on: bool) -> AppResult<()> {
    let conflict = if t.is_some() { "(user_id, title_id) WHERE title_id IS NOT NULL" } else { "(user_id, episode_id) WHERE episode_id IS NOT NULL" };
    let now = Utc::now().to_rfc3339();
    let extra = if col == "played" && on { ", position = 0, play_count = watch_state.play_count + 1, last_played = excluded.last_played" } else if col == "played" { ", position = 0" } else { "" };
    sqlx::query(&format!(
        "INSERT INTO watch_state (user_id, title_id, episode_id, {col}, last_played) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT {conflict} DO UPDATE SET {col} = excluded.{col}{extra}"
    ))
    .bind(uid)
    .bind(t)
    .bind(e)
    .bind(on)
    .bind(&now)
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn favorite(State(state): State<AppState>, jf: Jf, Path(id): Path<String>) -> AppResult<Json<Value>> {
    set_state(&state, jf.user.id, &id, "favorite", true).await
}
async fn unfavorite(State(state): State<AppState>, jf: Jf, Path(id): Path<String>) -> AppResult<Json<Value>> {
    set_state(&state, jf.user.id, &id, "favorite", false).await
}
async fn played(State(state): State<AppState>, jf: Jf, Path(id): Path<String>) -> AppResult<Json<Value>> {
    set_state(&state, jf.user.id, &id, "played", true).await
}
async fn unplayed(State(state): State<AppState>, jf: Jf, Path(id): Path<String>) -> AppResult<Json<Value>> {
    set_state(&state, jf.user.id, &id, "played", false).await
}
async fn favorite_u(State(state): State<AppState>, jf: Jf, Path((_u, id)): Path<(String, String)>) -> AppResult<Json<Value>> {
    set_state(&state, jf.user.id, &id, "favorite", true).await
}
async fn unfavorite_u(State(state): State<AppState>, jf: Jf, Path((_u, id)): Path<(String, String)>) -> AppResult<Json<Value>> {
    set_state(&state, jf.user.id, &id, "favorite", false).await
}
async fn played_u(State(state): State<AppState>, jf: Jf, Path((_u, id)): Path<(String, String)>) -> AppResult<Json<Value>> {
    set_state(&state, jf.user.id, &id, "played", true).await
}
async fn unplayed_u(State(state): State<AppState>, jf: Jf, Path((_u, id)): Path<(String, String)>) -> AppResult<Json<Value>> {
    set_state(&state, jf.user.id, &id, "played", false).await
}

async fn user_data_get(State(state): State<AppState>, jf: Jf, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let (t, e) = split(Jid::parse(&id).ok_or(AppError::NotFound)?)?;
    Ok(Json(user_data(&state, jf.user.id, t, e, &id, 0.0).await?))
}

async fn user_data_set(State(state): State<AppState>, jf: Jf, Path(id): Path<String>, Json(body): Json<Value>) -> AppResult<StatusCode> {
    if let Some(f) = body.get("IsFavorite").and_then(Value::as_bool) {
        let _ = set_state(&state, jf.user.id, &id, "favorite", f).await?;
    }
    if let Some(p) = body.get("Played").and_then(Value::as_bool) {
        let _ = set_state(&state, jf.user.id, &id, "played", p).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
