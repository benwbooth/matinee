//! More about a title than the library keeps: who's in it and who made it,
//! ratings (IMDb, Rotten Tomatoes, Metacritic), the network or studio, where
//! it streams, awards. Where the *arr apps get theirs, with no keys: Radarr's
//! metadata service for movies (the cast with photos, director, writers,
//! IMDb/TMDB/Metacritic/Rotten Tomatoes ratings, studio) and Sonarr's Skyhook
//! for shows (the cast with photos, rating, network); Cinemeta for awards and
//! what those don't have. Optional: TMDB (tmdb.api_key) for every streaming
//! service in metadata.region and show creators; OMDb (omdb.api_key) for
//! Rotten Tomatoes and Metacritic on shows. Each answer is cached a day.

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
    /// The show's network ("Netflix", "HBO") or the movie's studio.
    pub network: String,
    pub trailer: Option<String>,
    /// What would add more: "tmdb" (cast photos, where to watch), "omdb" (Rotten Tomatoes, Metacritic).
    pub missing_keys: Vec<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/titles/{id}/about", get(about)).route("/api/keys/check", axum::routing::post(check_key))
}

#[derive(serde::Deserialize)]
struct KeyCheck {
    /// tmdb or omdb
    service: String,
    key: String,
}

/// Whether a TMDB or OMDb key works (the setup guides check before saving).
async fn check_key(_owner: crate::auth::Owner, Json(k): Json<KeyCheck>) -> AppResult<Json<String>> {
    let key = k.key.trim();
    if key.is_empty() {
        return Err(crate::error::bad("Paste the key first."));
    }
    if key.starts_with("eyJ") {
        return Err(crate::error::bad("That's TMDB's long Read Access Token: use the short API Key above it on the same page."));
    }
    let enc: String = url::form_urlencoded::byte_serialize(key.as_bytes()).collect();
    let (url, name) = match k.service.as_str() {
        "tmdb" => (format!("{TMDB}/configuration?api_key={enc}"), "TMDB"),
        "omdb" => (format!("https://www.omdbapi.com/?i=tt0111161&apikey={enc}"), "OMDb"),
        _ => return Err(crate::error::bad("Which service?")),
    };
    let res = HTTP.get(&url).send().await.map_err(|e| crate::error::bad(format!("Couldn't reach {name}: {}", e.without_url())))?;
    let status = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if k.service == "omdb" {
        if body.get("Response").and_then(Value::as_str) == Some("True") {
            return Ok(Json("The OMDb key works.".into()));
        }
        let why = s(&body, "Error");
        if why.to_lowercase().contains("not activated") {
            return Err(crate::error::bad("OMDb hasn't activated this key yet: click the link in the email OMDb sent, then try again."));
        }
        return Err(crate::error::bad(if why.is_empty() { "OMDb didn't accept that key.".to_owned() } else { format!("OMDb says: {why}") }));
    }
    if status.is_success() {
        Ok(Json("The TMDB key works.".into()))
    } else {
        Err(crate::error::bad("TMDB didn't accept that key. Copy the API Key from themoviedb.org › Settings › API (the short one)."))
    }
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

    // Where the *arr apps get theirs (no key): Radarr's service for movies,
    // Skyhook for shows.
    if movie {
        let radarr = crate::acquire::metadata::radarr_api(&state);
        let url = match (id_of("tmdb"), imdb.as_deref()) {
            (Some(t), _) => Some(format!("{radarr}/v1/movie/{t}")),
            (None, Some(i)) => Some(format!("{radarr}/v1/movie/imdb/{i}")),
            _ => None,
        };
        let m = match url { Some(u) => get_json(&u).await, None => None };
        let m = match m { Some(Value::Array(a)) => a.into_iter().next(), other => other };
        if let Some(m) = m {
            let headshot = |p: &Value| p.get("Images").and_then(Value::as_array).and_then(|a| a.iter().find(|i| s(i, "CoverType") == "Headshot")).map(|i| s(i, "Url").replace("/original/", "/w185/")).filter(|u| !u.is_empty());
            let credits = m.get("Credits").cloned().unwrap_or(Value::Null);
            let cast: Vec<Person> = credits.get("Cast").and_then(Value::as_array).into_iter().flatten().take(30).map(|p| Person { name: s(p, "Name"), role: s(p, "Character"), image: headshot(p) }).filter(|p| !p.name.is_empty()).collect();
            if !cast.is_empty() {
                out.cast = cast;
            }
            let crew: Vec<&Value> = credits.get("Crew").and_then(Value::as_array).into_iter().flatten().collect();
            let directors: Vec<Person> = crew.iter().filter(|p| s(p, "Job") == "Director").map(|p| Person { name: s(p, "Name"), role: "Director".into(), image: headshot(p) }).collect();
            if !directors.is_empty() {
                out.makers = directors;
            }
            let mut writers: Vec<String> = crew.iter().filter(|p| matches!(s(p, "Job").as_str(), "Screenplay" | "Writer" | "Story" | "Novel" | "Author")).map(|p| s(p, "Name")).collect();
            writers.dedup();
            if !writers.is_empty() {
                out.writers = Vec::new();
                for w in writers {
                    if !out.writers.contains(&w) {
                        out.writers.push(w);
                    }
                }
            }
            out.network = s(&m, "Studio");
            if out.trailer.is_none() {
                out.trailer = Some(s(&m, "YoutubeTrailerId")).filter(|t| !t.is_empty());
            }
            let r = m.get("MovieRatings").cloned().unwrap_or(Value::Null);
            let val = |k: &str| r.get(k).and_then(|x| x.get("Value")).and_then(Value::as_f64).filter(|v| *v > 0.0);
            out.ratings.clear();
            if let Some(v) = val("Imdb") {
                out.ratings.push(Rating { source: "imdb".into(), label: "IMDb".into(), value: format!("{v:.1}/10"), url: imdb.as_ref().map(|i| format!("https://www.imdb.com/title/{i}/")) });
            }
            if let Some(v) = val("RottenTomatoes") {
                out.ratings.push(Rating { source: "rotten_tomatoes".into(), label: "Rotten Tomatoes".into(), value: format!("{v:.0}%"), url: None });
            }
            if let Some(v) = val("Metacritic") {
                out.ratings.push(Rating { source: "metacritic".into(), label: "Metacritic".into(), value: format!("{v:.0}/100"), url: None });
            }
            if let Some(v) = val("Tmdb") {
                out.ratings.push(Rating { source: "tmdb".into(), label: "TMDB".into(), value: format!("{:.0}%", v * 10.0), url: id_of("tmdb").map(|t| format!("https://www.themoviedb.org/movie/{t}")) });
            }
        }
    } else if let Some(tvdb) = id_of("tvdb") {
        let skyhook = crate::acquire::metadata::skyhook(&state);
        if let Some(m) = get_json(&format!("{skyhook}/v1/tvdb/shows/en/{tvdb}")).await {
            let cast: Vec<Person> = m.get("actors").and_then(Value::as_array).into_iter().flatten().take(30).map(|p| Person {
                name: s(p, "name"),
                role: s(p, "character").split('|').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "),
                image: Some(s(p, "image")).filter(|u| !u.is_empty()),
            }).filter(|p| !p.name.is_empty()).collect();
            if !cast.is_empty() {
                out.cast = cast;
            }
            out.network = Some(s(&m, "originalNetwork")).filter(|n| !n.is_empty()).unwrap_or_else(|| s(&m, "network"));
            let rating = m.pointer("/rating/value").and_then(|v| v.as_str().and_then(|x| x.parse::<f64>().ok()).or_else(|| v.as_f64())).filter(|v| *v > 0.0);
            if let Some(v) = rating {
                out.ratings.retain(|r| r.source != "tvdb");
                out.ratings.push(Rating { source: "tvdb".into(), label: "TVDB".into(), value: format!("{v:.1}/10"), url: Some(format!("https://thetvdb.com/?tab=series&id={tvdb}")) });
            }
        }
    }

    // TMDB (key): every streaming service, creators.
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
                if !cast.is_empty() && out.cast.iter().all(|p| p.image.is_none()) {
                    out.cast = cast;
                }
                let photo = |p: &Value| Some(s(p, "profile_path")).filter(|x| !x.is_empty()).map(|x| format!("{TMDB_IMG}/w185{x}"));
                let makers: Vec<Person> = if movie {
                    c.get("crew").and_then(Value::as_array).into_iter().flatten().filter(|p| s(p, "job") == "Director").map(|p| Person { name: s(p, "name"), role: "Director".into(), image: photo(p) }).collect()
                } else {
                    v.get("created_by").and_then(Value::as_array).into_iter().flatten().map(|p| Person { name: s(p, "name"), role: "Creator".into(), image: photo(p) }).collect()
                };
                if !makers.is_empty() && (out.makers.is_empty() || !movie) {
                    out.makers = makers;
                }
                if movie && out.writers.is_empty() {
                    out.writers = c.get("crew").and_then(Value::as_array).into_iter().flatten().filter(|p| matches!(s(p, "department").as_str(), "Writing")).map(|p| s(p, "name")).collect();
                    out.writers.dedup();
                }
                let vote = v.get("vote_average").and_then(Value::as_f64).unwrap_or(0.0);
                if vote > 0.0 && !out.ratings.iter().any(|r| r.source == "tmdb") {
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
                let (key, label, url): (&str, &str, Option<String>) = match src.as_str() {
                    "Rotten Tomatoes" => ("rotten_tomatoes", "Rotten Tomatoes", None),
                    "Metacritic" => ("metacritic", "Metacritic", None),
                    _ => continue,
                };
                if !out.ratings.iter().any(|x| x.source == key) {
                    out.ratings.push(Rating { source: key.into(), label: label.into(), value: val, url });
                }
            }
            if out.awards.is_empty() {
                out.awards = s(&v, "Awards").replace("N/A", "");
            }
        }
    }
    Ok(Json(out))
}
