//! More about a title than the library keeps: who's in it and who made it,
//! ratings (IMDb, Rotten Tomatoes, Metacritic), where it streams (Netflix,
//! Prime Video...), awards. From Cinemeta (no key: top cast, director,
//! writers, IMDb rating, awards), TMDB (tmdb.api_key: the full cast with
//! photos, creators, where to watch in metadata.region) and OMDb
//! (omdb.api_key: Rotten Tomatoes and Metacritic). Each answer is cached a day.

use crate::auth::User;
use crate::error::{AppError, AppResult};
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const TMDB: &str = "https://api.themoviedb.org/3";
const TMDB_IMG: &str = "https://image.tmdb.org/t/p";
const CINEMETA: &str = "https://v3-cinemeta.strem.io";

#[derive(Debug, Clone, Default, Serialize)]
pub struct Person {
    pub name: String,
    /// The part they play, or their job.
    pub role: String,
    pub image: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Rating {
    /// imdb, rotten_tomatoes, metacritic, tmdb
    pub source: String,
    pub label: String,
    /// "8.4/10", "94%", "81/100"
    pub value: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Provider {
    pub name: String,
    pub logo: Option<String>,
    /// stream (subscription), free, ads, rent, buy
    pub kind: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct About {
    pub cast: Vec<Person>,
    /// Directors (movies) or creators (shows).
    pub makers: Vec<Person>,
    pub writers: Vec<String>,
    pub ratings: Vec<Rating>,
    pub providers: Vec<Provider>,
    /// JustWatch's page for where to watch it (from TMDB).
    pub providers_link: Option<String>,
    pub region: String,
    pub awards: String,
    pub country: String,
    pub trailer: Option<String>,
    /// What would add more: "tmdb" (cast photos, where to watch), "omdb" (Rotten Tomatoes, Metacritic).
    pub missing_keys: Vec<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/titles/{id}/about", get(about))
}

static HTTP: LazyLock<reqwest::Client> =
    LazyLock::new(|| reqwest::Client::builder().user_agent(crate::indexers::USER_AGENT).timeout(Duration::from_secs(10)).build().expect("HTTP client"));
static CACHE: LazyLock<Mutex<HashMap<String, (Instant, Value)>>> = LazyLock::new(Default::default);

async fn get_json(url: &str) -> Option<Value> {
    if let Some((at, v)) = CACHE.lock().unwrap().get(url).cloned() {
        if at.elapsed() < Duration::from_secs(86400) {
            return Some(v);
        }
    }
    let v: Value = HTTP.get(url).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
    let mut c = CACHE.lock().unwrap();
    if c.len() > 2000 {
        c.clear();
    }
    c.insert(url.to_owned(), (Instant::now(), v.clone()));
    Some(v)
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}
fn strings(v: &Value, k: &str) -> Vec<String> {
    match v.get(k) {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
        Some(Value::String(t)) => t.split(',').map(|x| x.trim().to_owned()).filter(|x| !x.is_empty()).collect(),
        _ => Vec::new(),
    }
}

async fn about(State(state): State<AppState>, _user: User, Path(id): Path<i64>) -> AppResult<Json<About>> {
    let kind: String = sqlx::query_scalar("SELECT kind FROM titles WHERE id = ?").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let ids: Vec<(String, String)> = sqlx::query_as("SELECT kind, value FROM external_ids WHERE title_id = ?").bind(id).fetch_all(&state.db).await?;
    let id_of = |k: &str| ids.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.clone());
    let movie = kind == "movie";
    let imdb = id_of("imdb");
    let tmdb_key = state.settings.text("tmdb.api_key");
    let omdb_key = state.settings.text("omdb.api_key");
    let region = { let r = state.settings.text("metadata.region"); if r.trim().is_empty() { "US".to_owned() } else { r.trim().to_uppercase() } };
    let mut out = About { region: region.clone(), ..Default::default() };

    // Cinemeta (no key): names, director, writers, IMDb rating, awards.
    if let Some(imdb) = imdb.as_deref() {
        if let Some(m) = get_json(&format!("{CINEMETA}/meta/{}/{imdb}.json", if movie { "movie" } else { "series" })).await.and_then(|v| v.get("meta").cloned()) {
            out.cast = strings(&m, "cast").into_iter().map(|n| Person { name: n, ..Default::default() }).collect();
            out.makers = strings(&m, "director").into_iter().map(|n| Person { name: n, role: "Director".into(), ..Default::default() }).collect();
            out.writers = strings(&m, "writer");
            out.awards = s(&m, "awards");
            out.country = s(&m, "country");
            out.trailer = m.get("trailers").and_then(Value::as_array).and_then(|a| a.first()).map(|t| s(t, "source")).filter(|t| !t.is_empty());
            let r = s(&m, "imdbRating");
            if !r.is_empty() {
                out.ratings.push(Rating { source: "imdb".into(), label: "IMDb".into(), value: format!("{r}/10"), url: Some(format!("https://www.imdb.com/title/{imdb}/")) });
            }
        }
    }

    // TMDB (key): the full cast with photos, creators, where to watch.
    if tmdb_key.trim().is_empty() {
        out.missing_keys.push("tmdb".into());
    } else {
        let mut tmdb = id_of("tmdb");
        if tmdb.is_none() && let Some(imdb) = imdb.as_deref() {
            let found = get_json(&format!("{TMDB}/find/{imdb}?external_source=imdb_id&api_key={tmdb_key}")).await;
            tmdb = found.and_then(|f| f.get(if movie { "movie_results" } else { "tv_results" }).and_then(Value::as_array).and_then(|a| a.first()).and_then(|x| x.get("id")).and_then(Value::as_i64)).map(|x| x.to_string());
        }
        if let Some(t) = tmdb {
            let path = if movie { "movie" } else { "tv" };
            let credits = if movie { "credits" } else { "aggregate_credits" };
            if let Some(v) = get_json(&format!("{TMDB}/{path}/{t}?append_to_response={credits},watch/providers&api_key={tmdb_key}")).await {
                let c = v.get(credits).cloned().unwrap_or(Value::Null);
                let cast: Vec<Person> = c.get("cast").and_then(Value::as_array).into_iter().flatten().take(20).map(|p| Person {
                    name: s(p, "name"),
                    role: if movie { s(p, "character") } else {
                        p.get("roles").and_then(Value::as_array).and_then(|r| r.first()).map(|r| s(r, "character")).unwrap_or_default()
                    },
                    image: Some(s(p, "profile_path")).filter(|x| !x.is_empty()).map(|x| format!("{TMDB_IMG}/w185{x}")),
                }).filter(|p| !p.name.is_empty()).collect();
                if !cast.is_empty() {
                    out.cast = cast;
                }
                let photo = |p: &Value| Some(s(p, "profile_path")).filter(|x| !x.is_empty()).map(|x| format!("{TMDB_IMG}/w185{x}"));
                let makers: Vec<Person> = if movie {
                    c.get("crew").and_then(Value::as_array).into_iter().flatten().filter(|p| s(p, "job") == "Director").map(|p| Person { name: s(p, "name"), role: "Director".into(), image: photo(p) }).collect()
                } else {
                    v.get("created_by").and_then(Value::as_array).into_iter().flatten().map(|p| Person { name: s(p, "name"), role: "Creator".into(), image: photo(p) }).collect()
                };
                if !makers.is_empty() {
                    out.makers = makers;
                }
                if movie && out.writers.is_empty() {
                    out.writers = c.get("crew").and_then(Value::as_array).into_iter().flatten().filter(|p| matches!(s(p, "department").as_str(), "Writing")).map(|p| s(p, "name")).collect();
                    out.writers.dedup();
                }
                let vote = v.get("vote_average").and_then(Value::as_f64).unwrap_or(0.0);
                if vote > 0.0 {
                    out.ratings.push(Rating { source: "tmdb".into(), label: "TMDB".into(), value: format!("{:.0}%", vote * 10.0), url: Some(format!("https://www.themoviedb.org/{path}/{t}")) });
                }
                if let Some(p) = v.pointer(&format!("/watch/providers/results/{region}")) {
                    out.providers_link = Some(s(p, "link")).filter(|l| !l.is_empty());
                    for (key, kind) in [("flatrate", "stream"), ("free", "free"), ("ads", "ads"), ("rent", "rent"), ("buy", "buy")] {
                        for x in p.get(key).and_then(Value::as_array).into_iter().flatten() {
                            let name = s(x, "provider_name");
                            if !name.is_empty() && !out.providers.iter().any(|q| q.name == name) {
                                out.providers.push(Provider { name, kind: kind.into(), logo: Some(s(x, "logo_path")).filter(|l| !l.is_empty()).map(|l| format!("{TMDB_IMG}/w92{l}")) });
                            }
                        }
                    }
                }
            }
        }
    }

    // OMDb (key): Rotten Tomatoes and Metacritic.
    if omdb_key.trim().is_empty() {
        out.missing_keys.push("omdb".into());
    } else if let Some(imdb) = imdb.as_deref() {
        if let Some(v) = get_json(&format!("https://www.omdbapi.com/?i={imdb}&apikey={omdb_key}")).await {
            for r in v.get("Ratings").and_then(Value::as_array).into_iter().flatten() {
                let (src, val) = (s(r, "Source"), s(r, "Value"));
                let (key, label, url) = match src.as_str() {
                    "Rotten Tomatoes" => ("rotten_tomatoes", "Rotten Tomatoes", None),
                    "Metacritic" => ("metacritic", "Metacritic", None),
                    _ => continue,
                };
                out.ratings.push(Rating { source: key.into(), label: label.into(), value: val, url });
            }
            if out.awards.is_empty() {
                out.awards = s(&v, "Awards").replace("N/A", "");
            }
        }
    }
    Ok(Json(out))
}
