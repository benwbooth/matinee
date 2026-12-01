//! Matinee's own Torznab feeds, one per indexer (`/torznab/{id}/api`), so
//! Sonarr, Radarr, Sportarr (and any other tool) search through Matinee the
//! way they searched through Prowlarr. Like the old debrid-cache-proxy, a
//! release Premiumize already has carries `tag=internal`, which those apps
//! rank first. Download links point back here (`/torznab/{id}/dl`), so site
//! cookies and passkeys never leave Matinee.

use super::definition::{newznab_id, Definition};
use super::engine::Query;
use super::{feed_base, feed_key, load_any, mark_cached, search_with, to_source, Purpose, SearchOpts};
use crate::AppState;
use axum::extract::{Path, Query as Q, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use base64ct::{Base64UrlUnpadded, Encoding};
use matinee_core::{Source, SourceRef};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

pub fn routes() -> Router<AppState> {
    Router::new().route("/torznab/{id}/api", get(api)).route("/torznab/{id}/dl", get(download))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Params {
    t: String,
    apikey: String,
    q: String,
    season: String,
    ep: String,
    imdbid: String,
    tvdbid: String,
    tmdbid: String,
    cat: String,
    limit: Option<usize>,
    offset: Option<usize>,
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn xml(status: StatusCode, body: String) -> Response {
    (status, [(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")], body).into_response()
}

fn error(code: u32, text: &str) -> Response {
    // Torznab errors come back as HTTP 200 with an <error> element.
    xml(StatusCode::OK, format!(r#"<?xml version="1.0" encoding="UTF-8"?><error code="{code}" description="{}"/>"#, xml_escape(text)))
}

fn key_ok(state: &AppState, given: &str, headers: &HeaderMap) -> bool {
    let want = feed_key(state);
    let header_key = headers.get("x-api-key").and_then(|v| v.to_str().ok()).unwrap_or_default();
    (!given.is_empty() && given == want) || (!header_key.is_empty() && header_key == want)
}

/// Which app is asking, from its User-Agent.
fn source_of(headers: &HeaderMap) -> &'static str {
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or_default().to_lowercase();
    if ua.contains("sonarr") {
        "sonarr"
    } else if ua.contains("radarr") {
        "radarr"
    } else if ua.contains("sportarr") {
        "sportarr"
    } else {
        "torznab"
    }
}

/// Standard Newznab category names.
const CATEGORY_NAMES: &[(u32, &str)] = &[
    (1000, "Console"), (2000, "Movies"), (2010, "Movies/Foreign"), (2020, "Movies/Other"), (2030, "Movies/SD"), (2040, "Movies/HD"),
    (2045, "Movies/UHD"), (2050, "Movies/BluRay"), (2060, "Movies/3D"), (2070, "Movies/DVD"), (2080, "Movies/WEB-DL"), (2090, "Movies/x265"),
    (3000, "Audio"), (4000, "PC"), (5000, "TV"), (5010, "TV/WEB-DL"), (5020, "TV/Foreign"), (5030, "TV/SD"), (5040, "TV/HD"),
    (5045, "TV/UHD"), (5050, "TV/Other"), (5060, "TV/Sport"), (5070, "TV/Anime"), (5080, "TV/Documentary"), (5090, "TV/x265"),
    (6000, "XXX"), (7000, "Books"), (8000, "Other"),
];

fn category_name(id: u32) -> &'static str {
    CATEGORY_NAMES.iter().find(|(i, _)| *i == id).map(|(_, n)| *n).unwrap_or("Other")
}

/// The Newznab categories (top level and children) a definition maps to.
fn categories(def: Option<&Definition>) -> Vec<u32> {
    let mut out: Vec<u32> = match def {
        Some(d) => d.category_map().iter().filter_map(|(_, n)| newznab_id(n)).flat_map(|c| [c / 1000 * 1000, c]).collect(),
        None => vec![2000, 5000],
    };
    out.sort();
    out.dedup();
    out
}

fn caps(name: &str, def: Option<&Definition>) -> String {
    let params = |mode: &str, always: &[&str]| -> String {
        let mut p: Vec<String> = always.iter().map(|s| s.to_string()).collect();
        if let Some(d) = def {
            for x in d.caps.modes.get(mode).into_iter().flatten() {
                // Only what Matinee passes on.
                if matches!(x.as_str(), "q" | "season" | "ep" | "imdbid" | "tvdbid" | "tmdbid") && !p.contains(x) {
                    p.push(x.clone());
                }
            }
        }
        p.join(",")
    };
    let cats = categories(def);
    let mut cat_xml = String::new();
    for top in cats.iter().filter(|c| *c % 1000 == 0) {
        cat_xml.push_str(&format!(r#"<category id="{top}" name="{}">"#, category_name(*top)));
        for sub in cats.iter().filter(|c| *c % 1000 != 0 && *c / 1000 * 1000 == *top) {
            cat_xml.push_str(&format!(r#"<subcat id="{sub}" name="{}"/>"#, category_name(*sub)));
        }
        cat_xml.push_str("</category>");
    }
    let has = |c: u32| cats.iter().any(|x| *x / 1000 * 1000 == c);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<caps>
  <server title="Matinee: {}"/>
  <limits default="100" max="100"/>
  <searching>
    <search available="yes" supportedParams="q"/>
    <tv-search available="{}" supportedParams="{}"/>
    <movie-search available="{}" supportedParams="{}"/>
    <music-search available="no" supportedParams="q"/>
    <audio-search available="no" supportedParams="q"/>
    <book-search available="no" supportedParams="q"/>
  </searching>
  <categories>{cat_xml}</categories>
</caps>"#,
        xml_escape(name),
        if has(5000) || def.is_none() { "yes" } else { "no" },
        params("tv-search", &["q", "season", "ep"]),
        if has(2000) || def.is_none() { "yes" } else { "no" },
        params("movie-search", &["q"]),
    )
}

/// A title from the catalog for an id, when the site can't search by ids.
async fn title_for(state: &AppState, kind: &str, value: &str) -> Option<(String, Option<i64>)> {
    let r = sqlx::query("SELECT t.title, t.year FROM external_ids x JOIN titles t ON t.id = x.title_id WHERE x.kind = ? AND x.value = ? LIMIT 1").bind(kind).bind(value).fetch_optional(&state.db).await.ok()??;
    Some((super::search_words(&r.get::<String, _>("title")), r.get("year")))
}

// ---------- Signed download links ----------

#[derive(Serialize, Deserialize)]
struct Link {
    i: i64,
    t: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    m: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    d: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    h: Option<String>,
}

/// HMAC-SHA256 (so only links Matinee made are fetched through the VPN).
fn hmac(key: &[u8], msg: &[u8]) -> String {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).chain(msg.iter().copied()).collect();
    let inner = Sha256::digest(&inner);
    let outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).chain(inner.iter().copied()).collect();
    Sha256::digest(&outer).iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn dl_url(state: &AppState, s: &Source) -> String {
    let link = Link { i: s.indexer_id, t: s.title.clone(), m: s.magnet.clone(), d: s.download.clone().or(s.details.clone()), h: s.infohash.clone() };
    let payload = Base64UrlUnpadded::encode_string(serde_json::to_string(&link).unwrap_or_default().as_bytes());
    let key = feed_key(state);
    let sig = hmac(key.as_bytes(), payload.as_bytes());
    let file: String = url::form_urlencoded::byte_serialize(s.title.as_bytes()).collect();
    format!("{}/torznab/{}/dl?apikey={key}&link={payload}&sig={sig}&file={file}", feed_base(state), s.indexer_id)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DlParams {
    apikey: String,
    link: String,
    sig: String,
}

async fn download(State(state): State<AppState>, Path(id): Path<i64>, headers: HeaderMap, p: Q<DlParams>) -> Response {
    if !key_ok(&state, &p.apikey, &headers) {
        return (StatusCode::UNAUTHORIZED, "wrong API key").into_response();
    }
    let key = feed_key(&state);
    if hmac(key.as_bytes(), p.link.as_bytes()) != p.sig {
        return (StatusCode::FORBIDDEN, "that link wasn't made by Matinee").into_response();
    }
    let Some(link) = Base64UrlUnpadded::decode_vec(&p.link).ok().and_then(|b| serde_json::from_slice::<Link>(&b).ok()).filter(|l| l.i == id) else {
        return (StatusCode::BAD_REQUEST, "bad link").into_response();
    };
    let src = SourceRef { title: link.t.clone(), magnet: link.m, download: link.d, infohash: link.h, indexer_id: link.i };
    match super::fetch_release(&state, &src, source_of(&headers)).await {
        Ok((Some(m), None, _)) => (StatusCode::FOUND, [(header::LOCATION, m)]).into_response(),
        Ok((_, Some(bytes), _)) => {
            let name: String = link.t.chars().map(|c| if c.is_alphanumeric() || " .-_[]()".contains(c) { c } else { '_' }).collect();
            (StatusCode::OK, [(header::CONTENT_TYPE, "application/x-bittorrent".to_owned()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}.torrent\""))], bytes).into_response()
        }
        Ok((None, None, _)) => (StatusCode::NOT_FOUND, "that release has no link").into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("{e:#}")).into_response(),
    }
}

// ---------- Searches ----------

/// Info hashes found by reading detail pages or .torrent files, by link.
static HASHES: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Default::default);

/// Finds hashes for releases that only have a details page or a .torrent link
/// (a bounded wait; whatever isn't done in time stays unmarked).
async fn fill_hashes(state: &AppState, list: &mut [Source]) {
    let mut jobs = Vec::new();
    for (i, s) in list.iter_mut().enumerate() {
        if s.infohash.is_some() {
            continue;
        }
        let key = s.download.clone().or(s.details.clone()).unwrap_or_default();
        if key.is_empty() {
            continue;
        }
        if let Some(known) = HASHES.lock().unwrap().get(&key).cloned() {
            s.infohash = known;
            continue;
        }
        if jobs.len() >= 15 {
            continue;
        }
        let (state, src) = (state.clone(), SourceRef { title: s.title.clone(), magnet: s.magnet.clone(), download: s.download.clone(), infohash: None, indexer_id: s.indexer_id });
        jobs.push((i, key, tokio::spawn(async move {
            let r = super::resolve_source(&state, &src).await.ok()?;
            if let Some(h) = r.infohash.clone().or_else(|| r.magnet.as_deref().and_then(crate::premiumize::magnet_hash)) {
                return Some(h);
            }
            let link = r.download?;
            let http = super::http_no_redirect(&state).ok()?;
            match super::engine::grab(&http, None, &link).await.ok()? {
                super::engine::Grabbed::Magnet(m) => crate::premiumize::magnet_hash(&m),
                super::engine::Grabbed::Torrent(b) => crate::torrent_stream::info_hash(&b),
            }
        })));
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(12);
    for (i, key, job) in jobs {
        match tokio::time::timeout_at(deadline, job).await {
            Ok(Ok(h)) => {
                HASHES.lock().unwrap().insert(key, h.clone());
                list[i].infohash = h;
            }
            _ => {}
        }
    }
    let mut m = HASHES.lock().unwrap();
    if m.len() > 20_000 {
        m.clear();
    }
}

fn pub_date(date: Option<&str>) -> String {
    date.and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok().map(|t| t.to_rfc2822()).or_else(|| chrono::DateTime::parse_from_rfc2822(d).ok().map(|t| t.to_rfc2822())))
        .unwrap_or_else(|| chrono::Utc::now().to_rfc2822())
}

async fn api(State(state): State<AppState>, Path(id): Path<i64>, headers: HeaderMap, p: Q<Params>) -> Response {
    let p = p.0;
    if !key_ok(&state, &p.apikey, &headers) {
        return error(100, "Invalid API Key");
    }
    let Ok(Some(row)) = sqlx::query("SELECT * FROM indexers WHERE id = ?").bind(id).fetch_optional(&state.db).await else {
        return error(201, "No such indexer");
    };
    let name: String = row.get("name");
    let ix = load_any(&state, &row).await;
    let def = ix.as_ref().and_then(|i| i.def().cloned());
    let t = p.t.to_lowercase();
    if t == "caps" {
        return xml(StatusCode::OK, caps(&name, def.as_ref()));
    }
    let mode = match t.as_str() {
        "search" => "search",
        "tvsearch" | "tv-search" => "tv-search",
        "movie" | "movie-search" => "movie-search",
        _ => return error(202, "No such function"),
    };
    if !row.get::<bool, _>("enabled") {
        return error(900, "This indexer is switched off in Matinee");
    }
    let num = |s: &str| s.trim().parse::<i64>().ok();
    let imdb = Some(p.imdbid.trim()).filter(|s| !s.is_empty()).map(|i| if i.starts_with("tt") { i.to_owned() } else { format!("tt{i:0>7}") });
    let (tvdb, tmdb) = (num(&p.tvdbid), num(&p.tmdbid));
    let cats: Vec<u32> = p.cat.split(',').filter_map(|c| c.trim().parse().ok()).collect();
    let mut keywords = p.q.trim().to_owned();
    let mut year = None;
    // The site can't search by these ids: search by the title instead (from Matinee's catalog).
    if keywords.is_empty() && (imdb.is_some() || tvdb.is_some() || tmdb.is_some()) {
        let supports = |param: &str| def.as_ref().is_some_and(|d| d.supports(mode, param));
        let usable = (imdb.is_some() && supports("imdbid")) || (tvdb.is_some() && supports("tvdbid")) || (tmdb.is_some() && supports("tmdbid"));
        if !usable {
            let found = match (&imdb, tvdb, tmdb) {
                (_, Some(t), _) if title_for(&state, "tvdb", &t.to_string()).await.is_some() => title_for(&state, "tvdb", &t.to_string()).await,
                (Some(i), _, _) if title_for(&state, "imdb", i).await.is_some() => title_for(&state, "imdb", i).await,
                (_, _, Some(t)) => title_for(&state, "tmdb", &t.to_string()).await,
                _ => None,
            };
            match found {
                Some((words, y)) => {
                    keywords = words;
                    year = y.filter(|_| mode == "movie-search");
                    if let Some(y) = year {
                        keywords = format!("{keywords} {y}");
                    }
                }
                None => return xml(StatusCode::OK, results(&state, &name, id, &[], &row)),
            }
        }
    }
    let rss = keywords.is_empty() && imdb.is_none() && tvdb.is_none() && tmdb.is_none();
    let query = Query { keywords, mode: mode.into(), season: num(&p.season), episode: num(&p.ep), imdb, tvdb, tmdb, year, categories: cats.clone() };
    let only = [id];
    let opts = SearchOpts { purpose: if rss { Purpose::Rss } else { Purpose::Automatic }, source: source_of(&headers), only: Some(&only) };
    let (found, errors, _) = search_with(&state, &[query], opts).await;
    if found.is_empty()
        && let Some((_, e)) = errors.first() {
            return error(900, e);
        }
    let mut list: Vec<Source> = found.into_iter().map(to_source).collect();
    // Requested categories only (a release without any takes the first asked for).
    if !cats.is_empty() {
        let fits = |c: u32| cats.iter().any(|w| if w % 1000 == 0 { c / 1000 * 1000 == *w } else { c == *w });
        list.retain(|s| s.categories.is_empty() || s.categories.iter().any(|c| fits(*c)));
        for s in &mut list {
            if s.categories.is_empty() {
                s.categories = vec![cats[0]];
            }
        }
    }
    list.sort_by(|a, b| b.date.cmp(&a.date).then(b.seeders.cmp(&a.seeders)));
    let offset = p.offset.unwrap_or(0);
    let limit = p.limit.unwrap_or(100).clamp(1, 100);
    let mut page: Vec<Source> = list.into_iter().skip(offset).take(limit).collect();
    if !crate::debrid::key(&state).is_empty() {
        fill_hashes(&state, &mut page).await;
        mark_cached(&state, &mut page).await;
    }
    xml(StatusCode::OK, results(&state, &name, id, &page, &row))
}

fn results(state: &AppState, name: &str, id: i64, list: &[Source], row: &sqlx::sqlite::SqliteRow) -> String {
    let ratio: Option<f64> = row.try_get("seed_ratio").ok().flatten();
    let seed_time: Option<i64> = row.try_get("seed_time").ok().flatten();
    let kind = state.indexers.get(&row.get::<String, _>("definition")).map(|d| d.kind.clone()).unwrap_or_else(|| "public".into());
    let mut items = String::new();
    for s in list {
        let dl = xml_escape(&dl_url(state, s));
        let mut attrs = String::new();
        let mut attr = |n: &str, v: String| attrs.push_str(&format!(r#"<torznab:attr name="{n}" value="{}"/>"#, xml_escape(&v)));
        for c in &s.categories {
            attr("category", c.to_string());
        }
        attr("size", s.size.to_string());
        if let Some(se) = s.seeders {
            attr("seeders", se.to_string());
            attr("peers", (se + s.leechers.unwrap_or(0)).to_string());
        }
        if let Some(h) = &s.infohash {
            attr("infohash", h.clone());
        }
        if let Some(m) = &s.magnet {
            attr("magneturl", m.clone());
        }
        attr("downloadvolumefactor", "1".into());
        attr("uploadvolumefactor", "1".into());
        if let Some(r) = ratio {
            attr("minimumratio", r.to_string());
        }
        if let Some(t) = seed_time {
            attr("minimumseedtime", (t * 60).to_string());
        }
        if s.cached {
            attr("tag", "internal".into());
        }
        let guid = s.infohash.clone().or(s.details.clone()).or(s.download.clone()).unwrap_or_else(|| s.title.clone());
        items.push_str(&format!(
            "<item><title>{}</title><guid isPermaLink=\"false\">{}</guid><type>{}</type>{}<pubDate>{}</pubDate><size>{}</size><link>{dl}</link>{}<enclosure url=\"{dl}\" length=\"{}\" type=\"application/x-bittorrent\"/>{attrs}</item>",
            xml_escape(&s.title),
            xml_escape(&guid),
            xml_escape(&kind),
            s.details.as_ref().map(|d| format!("<comments>{}</comments>", xml_escape(d))).unwrap_or_default(),
            pub_date(s.date.as_deref()),
            s.size,
            s.categories.first().map(|c| format!("<category>{c}</category>")).unwrap_or_default(),
            s.size,
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:torznab="http://torznab.com/schemas/2015/feed"><channel><atom:link href="{}/torznab/{id}/api" rel="self" type="application/rss+xml"/><title>Matinee: {}</title><description>Matinee's feed for {}</description>{items}</channel></rss>"#,
        feed_base(state),
        xml_escape(name),
        xml_escape(name),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn hmac_matches_rfc4231() {
        // RFC 4231 test case 2 (truncated to 128 bits).
        assert_eq!(super::hmac(b"Jefe", b"what do ya want for nothing?"), "5bdcc146bf60754e6a042426089575c7");
    }
}
