//! Runs a search with a Cardigann definition: builds the request(s), fetches
//! them (directly; .torrent downloads go through the VPN), picks rows out of the HTML or JSON reply and
//! turns each row's fields into a release.

use super::definition::{newznab_id, Definition, Field, Filter};
use super::filters::{self, scalar};
use super::template::{render, Vars};
use anyhow::{anyhow, bail, Context, Result};
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value as J;
use std::collections::HashMap;
use std::sync::LazyLock;

/// What to look for.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Query {
    pub keywords: String,
    /// "search", "tv-search" or "movie-search".
    pub mode: String,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub imdb: Option<String>,
    pub tvdb: Option<i64>,
    pub tmdb: Option<i64>,
    pub year: Option<i64>,
    /// Newznab categories (2000 movies, 5000 TV, ...); empty = everything.
    pub categories: Vec<u32>,
}

/// One result, as the indexer gave it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Release {
    pub indexer_id: i64,
    pub indexer: String,
    pub title: String,
    pub details: Option<String>,
    /// A .torrent URL (or a page the definition's download block reads).
    pub download: Option<String>,
    pub magnet: Option<String>,
    pub infohash: Option<String>,
    pub size: u64,
    pub seeders: Option<i64>,
    pub leechers: Option<i64>,
    pub date: Option<String>,
    pub categories: Vec<u32>,
    pub imdb: Option<String>,
    /// The download link has to be read from the details page first.
    #[serde(default)]
    pub needs_resolve: bool,
}

/// A configured indexer: its definition plus the settings that apply.
pub struct Indexer {
    pub id: i64,
    pub name: String,
    pub def: Definition,
    pub settings: HashMap<String, String>,
    /// Cookies from Matinee's own sign-in.
    pub session: Option<String>,
    /// Keeps the site's `requestDelay` between requests.
    pub pace: Option<std::sync::Arc<Pacer>>,
    /// Log each request and the start of each reply (secrets hidden).
    pub debug: bool,
    /// FlareSolverr, when this site may use it.
    pub flare: Option<Flare>,
    /// Cloudflare clearance from FlareSolverr (cookies, user agent), shared by this site's searches.
    pub clearance: std::sync::Arc<std::sync::Mutex<Option<(String, String)>>>,
}

/// Where FlareSolverr runs, and the proxy it should use (none for searches).
#[derive(Clone, Debug)]
pub struct Flare {
    pub url: String,
    pub proxy: String,
    pub timeout_ms: u64,
}

/// An address with its secret-looking values hidden.
pub fn redact(url: &str) -> String {
    let Ok(mut u) = url::Url::parse(url) else { return url.to_owned() };
    let secret = |k: &str| {
        let k = k.to_lowercase();
        ["pass", "key", "token", "auth", "sid", "secret", "hash", "uid", "cookie"].iter().any(|s| k.contains(s))
    };
    let pairs: Vec<(String, String)> = u.query_pairs().map(|(k, v)| (k.to_string(), if secret(&k) { "***".into() } else { v.to_string() })).collect();
    if !pairs.is_empty() {
        u.query_pairs_mut().clear().extend_pairs(pairs);
    }
    if u.password().is_some() {
        let _ = u.set_password(Some("***"));
    }
    u.to_string()
}

/// The error text for "the site signed us out" (the caller signs in again).
pub const SIGNED_OUT: &str = "signed out of the site";

/// Waits so requests to one site are at least `delay` apart.
pub struct Pacer {
    pub delay: std::time::Duration,
    last: tokio::sync::Mutex<Option<std::time::Instant>>,
}

impl Pacer {
    pub fn new(delay: std::time::Duration) -> Self {
        Pacer { delay, last: tokio::sync::Mutex::new(None) }
    }

    pub async fn wait(&self) {
        let mut last = self.last.lock().await;
        if let Some(t) = *last {
            let since = t.elapsed();
            if since < self.delay {
                tokio::time::sleep(self.delay - since).await;
            }
        }
        *last = Some(std::time::Instant::now());
    }
}

impl Indexer {
    /// The Cookie header: a pasted cookie and/or the sign-in's cookies.
    pub fn cookie_header(&self) -> Option<String> {
        let parts: Vec<String> = [self.settings.get("cookie").cloned(), self.session.clone()].into_iter().flatten().map(|c| c.trim().trim_end_matches(';').to_owned()).filter(|c| !c.is_empty()).collect();
        (!parts.is_empty()).then(|| parts.join("; "))
    }

    /// Adds cookies and a pasted user agent (or FlareSolverr's) to a request.
    pub fn prepare(&self, mut req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let clearance = self.clearance.lock().unwrap().clone();
        let mut cookie = self.cookie_header();
        if let Some((c, _)) = &clearance {
            cookie = Some(match cookie {
                Some(x) => format!("{x}; {c}"),
                None => c.clone(),
            });
        }
        if let Some(c) = cookie {
            req = req.header("cookie", c);
        }
        if let Some((_, ua)) = &clearance {
            req = req.header("user-agent", ua);
        } else if let Some(ua) = self.settings.get("useragent").filter(|u| !u.trim().is_empty()) {
            req = req.header("user-agent", ua.trim());
        }
        req
    }

    /// Sends a request (after the site's delay); the final address and the
    /// decoded page. Behind a Cloudflare check, asks FlareSolverr (through the
    /// VPN) for clearance and tries once more.
    pub async fn page(&self, req: reqwest::RequestBuilder) -> Result<(url::Url, String)> {
        let retry = req.try_clone();
        let r = self.page_once(req).await;
        match (r, retry, &self.flare) {
            (Err(e), Some(again), Some(flare)) if e.to_string().contains("Cloudflare") => {
                let url = again.try_clone().and_then(|r| r.build().ok()).map(|r| r.url().to_string()).unwrap_or_default();
                let (cookies, ua) = solve(flare, &url).await.with_context(|| format!("{e}; FlareSolverr couldn't get past it either"))?;
                *self.clearance.lock().unwrap() = Some((cookies, ua));
                self.page_once(again).await
            }
            (r, _, _) => r,
        }
    }

    async fn page_once(&self, req: reqwest::RequestBuilder) -> Result<(url::Url, String)> {
        if let Some(p) = &self.pace {
            p.wait().await;
        }
        let req = self.prepare(req);
        if !self.debug {
            return fetch_page(req, &self.def.encoding).await;
        }
        let (method, url) = req.try_clone().and_then(|r| r.build().ok()).map(|r| (r.method().to_string(), redact(r.url().as_str()))).unwrap_or_default();
        let started = std::time::Instant::now();
        let r = fetch_page(req, &self.def.encoding).await;
        match &r {
            Ok((final_url, body)) => tracing::info!(
                target: "matinee_server::indexers::debug",
                "{}: {method} {url} → {} in {} ms, {} bytes{}: {}",
                self.name,
                redact(final_url.as_str()),
                started.elapsed().as_millis(),
                body.len(),
                if final_url.as_str() != url { " (redirected)" } else { "" },
                body.chars().take(1500).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
            ),
            Err(e) => tracing::info!(target: "matinee_server::indexers::debug", "{}: {method} {url} failed after {} ms: {e:#}", self.name, started.elapsed().as_millis()),
        }
        r
    }

    /// The page shows we're not signed in (sent to the sign-in page, or the test mark is missing).
    fn signed_out(&self, final_url: &url::Url, body: &str, json: bool, vars: &Vars) -> bool {
        let Some(l) = self.def.login_block().filter(|_| self.def.signs_in()) else { return false };
        let base = url::Url::parse(&self.base_url()).ok();
        let login_path = render(&l.path, vars);
        if !login_path.is_empty()
            && let Some(lp) = base.as_ref().and_then(|b| b.join(login_path.trim_start_matches('/')).ok())
            && lp.path().trim_end_matches('/') == final_url.path().trim_end_matches('/')
            && lp.path() != "/"
        {
            return true;
        }
        if json || l.test.selector.is_empty() {
            return false;
        }
        let doc = Html::parse_document(body);
        select_first(doc.root_element(), &render(&l.test.selector, vars)).ok().flatten().is_none()
    }

    pub fn base_url(&self) -> String {
        let s = self.settings.get("sitelink").filter(|s| !s.is_empty()).cloned().or_else(|| self.def.links.first().cloned()).unwrap_or_default();
        if s.ends_with('/') { s } else { format!("{s}/") }
    }

    pub(super) fn vars(&self, keywords: &str, q: &Query, site_cats: &[String]) -> Vars {
        let mut config = self.settings.clone();
        config.insert("sitelink".into(), self.base_url());
        let mut query = HashMap::new();
        let mut put = |k: &str, v: Option<String>| {
            query.insert(k.to_owned(), v.unwrap_or_default());
        };
        put("Q", Some(q.keywords.clone()));
        put("Season", q.season.map(|s| s.to_string()));
        put("Ep", q.episode.map(|e| e.to_string()));
        put("IMDBID", q.imdb.clone());
        put("IMDBIDShort", q.imdb.as_ref().map(|i| i.trim_start_matches("tt").to_owned()));
        put("TVDBID", q.tvdb.map(|i| i.to_string()));
        put("TMDBID", q.tmdb.map(|i| i.to_string()));
        put("Year", q.year.map(|y| y.to_string()));
        put("Type", Some(q.mode.clone()));
        Vars { keywords: keywords.to_owned(), categories: site_cats.to_vec(), config, query, year: chrono::Utc::now().format("%Y").to_string(), ..Default::default() }
    }

    /// Site category ids for the wanted Newznab categories (a parent takes its children).
    fn site_categories(&self, wanted: &[u32]) -> Vec<String> {
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<String> = self
            .def
            .category_map()
            .into_iter()
            .filter(|(_, cat)| newznab_id(cat).is_some_and(|id| wanted.iter().any(|w| *w == id || (*w % 1000 == 0 && id / 1000 == w / 1000))))
            .map(|(id, _)| id)
            .collect();
        out.sort();
        out.dedup();
        out
    }

    fn release_categories(&self, value: &str) -> Vec<u32> {
        let v = value.trim();
        let mut out: Vec<u32> = self
            .def
            .caps
            .categorymappings
            .iter()
            .filter(|m| m.id == v || (!m.desc.is_empty() && m.desc.eq_ignore_ascii_case(v)))
            .filter_map(|m| newznab_id(&m.cat))
            .collect();
        if let Some(c) = self.def.caps.categories.get(v).and_then(|c| newznab_id(c)) {
            out.push(c);
        }
        out.sort();
        out.dedup();
        out
    }
}

/// Keywords as Prowlarr builds them: the term plus S01E02 / S01 for TV.
pub fn keywords_for(q: &Query) -> String {
    let mut k = q.keywords.trim().to_owned();
    if q.mode == "tv-search" {
        match (q.season, q.episode) {
            (Some(s), Some(e)) => k = format!("{k} S{s:02}E{e:02}"),
            (Some(s), None) => k = format!("{k} S{s:02}"),
            _ => {}
        }
    }
    k.trim().to_owned()
}

fn apply_filters(list: &[Filter], mut s: String, vars: &Vars) -> String {
    for f in list {
        let args = filters::args(&f.args);
        match filters::apply(&f.name, &args, &s, vars) {
            Some(v) => s = v,
            None => tracing::debug!(filter = %f.name, "unknown Cardigann filter, skipped"),
        }
    }
    s
}

pub async fn search(http: &reqwest::Client, ix: &Indexer, q: &Query) -> Result<Vec<Release>> {
    if ix.def.login.is_some() && ix.cookie_header().is_none() {
        if ix.def.signs_in() {
            bail!(SIGNED_OUT);
        }
        bail!("{} needs a cookie from your browser (Edit › Cookie): Matinee can't sign in to it by itself", ix.def.name);
    }
    let raw_keywords = keywords_for(q);
    let site_cats = ix.site_categories(&q.categories);
    let pre = ix.vars(&raw_keywords, q, &site_cats);
    let keywords = apply_filters(&ix.def.search.keywordsfilters, raw_keywords.clone(), &pre);
    let vars = ix.vars(&keywords, q, &site_cats);
    let base = url::Url::parse(&ix.base_url()).context("bad site address")?;
    let mut out = Vec::new();
    for path in ix.def.paths() {
        if !path.categories.is_empty() && !site_cats.is_empty() && !path.categories.iter().any(|c| site_cats.contains(c)) {
            continue;
        }
        let url_text = render(&path.path, &vars);
        let mut url = base.join(url_text.trim_start_matches('/')).with_context(|| format!("bad search path {url_text}"))?;
        if url_text.starts_with("http") {
            url = url::Url::parse(&url_text)?;
        }
        // Inputs: the search-wide ones (unless the path opts out), then the path's own.
        let mut inputs: Vec<(String, String)> = Vec::new();
        let mut raw = String::new();
        let mut add = |m: &serde_yaml::Mapping| {
            for (k, v) in m {
                let (k, v) = (scalar(k), render(&scalar(v), &vars));
                if k == "$raw" {
                    raw.push_str(&v);
                } else {
                    inputs.retain(|(x, _)| *x != k);
                    inputs.push((k, v));
                }
            }
        };
        if path.inheritinputs {
            add(&ix.def.search.inputs);
        }
        add(&path.inputs);
        let method = render(&path.method, &vars).to_lowercase();
        let mut req = if method == "post" {
            let mut body = serde_urlencoded::to_string(&inputs).unwrap_or_default();
            if !raw.is_empty() {
                body = if body.is_empty() { raw.clone() } else { format!("{body}&{raw}") };
            }
            http.post(url.clone()).header("content-type", "application/x-www-form-urlencoded").body(body)
        } else {
            {
                let mut qp = url.query_pairs_mut();
                for (k, v) in &inputs {
                    qp.append_pair(k, v);
                }
            }
            if !raw.is_empty() {
                let q = match url.query() { Some(q) if !q.is_empty() => format!("{q}&{raw}"), _ => raw.clone() };
                url.set_query(Some(&q));
            }
            http.get(url.clone())
        };
        for (k, v) in &ix.def.search.headers {
            let v = match v {
                serde_yaml::Value::Sequence(s) => s.first().map(scalar).unwrap_or_default(),
                v => scalar(v),
            };
            req = req.header(scalar(k), render(&v, &vars));
        }
        let (final_url, body) = ix.page(req).await?;
        if ix.signed_out(&final_url, &body, path.response.kind == "json", &vars) {
            bail!(SIGNED_OUT);
        }
        if !path.response.no_results_message.is_empty() && body.contains(&path.response.no_results_message) {
            continue;
        }
        let rows = if path.response.kind == "json" { json_rows(ix, &body, &vars)? } else { html_rows(ix, &body, &vars)? };
        let andmatch = ix.def.search.rows.filters.iter().any(|f| f.name == "andmatch");
        for mut r in rows {
            if andmatch && !and_match(&r.title, &q.keywords) {
                continue;
            }
            fix_links(&mut r, &base);
            r.needs_resolve = ix.def.download.as_ref().is_some_and(|d| !d.selectors.is_empty()) && r.magnet.is_none() && r.infohash.is_none();
            r.indexer_id = ix.id;
            r.indexer = ix.name.clone();
            out.push(r);
        }
    }
    Ok(out)
}

/// Every keyword word appears in the title.
fn and_match(title: &str, keywords: &str) -> bool {
    let t = title.to_lowercase();
    keywords.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).all(|w| t.contains(w))
}

fn fix_links(r: &mut Release, base: &url::Url) {
    let abs = |s: &str| if s.starts_with("magnet:") { s.to_owned() } else { base.join(s).map(|u| u.to_string()).unwrap_or_else(|_| s.to_owned()) };
    r.details = r.details.as_deref().filter(|d| !d.is_empty()).map(abs);
    if let Some(d) = r.download.take().filter(|d| !d.is_empty()) {
        if d.starts_with("magnet:") {
            r.magnet.get_or_insert(d);
        } else {
            r.download = Some(abs(&d));
        }
    }
    if let Some(h) = r.infohash.as_deref() {
        let h = h.trim().to_lowercase();
        r.infohash = (h.len() == 40 && h.chars().all(|c| c.is_ascii_hexdigit()) && h.chars().any(|c| c != '0')).then_some(h);
    }
    if r.infohash.is_none() {
        r.infohash = r.magnet.as_deref().and_then(crate::premiumize::magnet_hash);
    }
    // Many sites put the info hash in their links (torrentdownload.info/<HASH>/name).
    if r.infohash.is_none() {
        r.infohash = [r.download.as_deref(), r.details.as_deref()].into_iter().flatten().find_map(|u| HASH_IN_URL.captures(u).map(|c| c[1].to_lowercase()));
    }
    if r.magnet.is_none()
        && let Some(h) = &r.infohash {
            let name: String = url::form_urlencoded::byte_serialize(r.title.as_bytes()).collect();
            r.magnet = Some(format!("magnet:?xt=urn:btih:{h}&dn={name}"));
        }
}

/// Fetches a page, decoding it with the site's encoding; Cloudflare walls are named as such.
pub async fn fetch_text(req: reqwest::RequestBuilder, encoding: &str) -> Result<String> {
    Ok(fetch_page(req, encoding).await?.1)
}

/// Like fetch_text, with the address it ended up at.
pub async fn fetch_page(req: reqwest::RequestBuilder, encoding: &str) -> Result<(url::Url, String)> {
    let res = req.send().await.map_err(|e| anyhow!("can't reach the site ({})", e.without_url()))?;
    let final_url = res.url().clone();
    let status = res.status();
    let cf = res.headers().get("cf-mitigated").is_some() || res.headers().get("server").and_then(|s| s.to_str().ok()).is_some_and(|s| s.contains("cloudflare"));
    let bytes = res.bytes().await?;
    let enc = encoding_rs::Encoding::for_label(encoding.as_bytes()).unwrap_or(encoding_rs::UTF_8);
    let (text, _, _) = enc.decode(&bytes);
    if !status.is_success() {
        if cf && (status.as_u16() == 403 || status.as_u16() == 503) {
            bail!("the site is behind a Cloudflare check (HTTP {})", status.as_u16());
        }
        bail!("the site answered HTTP {}", status.as_u16());
    }
    if text.contains("<title>Just a moment...</title>") {
        bail!("the site is behind a Cloudflare check");
    }
    Ok((final_url, text.into_owned()))
}

/// Asks FlareSolverr to open a page and hands back
/// the Cloudflare clearance cookies and the user agent they belong to.
pub async fn solve(flare: &Flare, url: &str) -> Result<(String, String)> {
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_millis(flare.timeout_ms + 15_000)).build()?;
    let mut body = serde_json::json!({ "cmd": "request.get", "url": url, "maxTimeout": flare.timeout_ms });
    if !flare.proxy.is_empty() {
        body["proxy"] = serde_json::json!({ "url": flare.proxy });
    }
    let v: J = http
        .post(format!("{}/v1", flare.url.trim_end_matches('/')))
        .json(&body)
        .send()
        .await
        .map_err(|e| anyhow!("can't reach FlareSolverr ({})", e.without_url()))?
        .json()
        .await?;
    if v.get("status").and_then(J::as_str) != Some("ok") {
        bail!("FlareSolverr: {}", v.get("message").and_then(J::as_str).unwrap_or("failed"));
    }
    let sol = v.get("solution").context("FlareSolverr gave no solution")?;
    let cookies = sol
        .get("cookies")
        .and_then(J::as_array)
        .map(|a| a.iter().filter_map(|c| Some(format!("{}={}", c.get("name")?.as_str()?, c.get("value")?.as_str()?))).collect::<Vec<_>>().join("; "))
        .unwrap_or_default();
    let ua = sol.get("userAgent").and_then(J::as_str).unwrap_or(super::USER_AGENT).to_owned();
    if cookies.is_empty() {
        bail!("FlareSolverr got no cookies");
    }
    Ok((cookies, ua))
}

/// What a download link gives: a .torrent file or a magnet link.
pub enum Grabbed {
    Torrent(Vec<u8>),
    Magnet(String),
}

/// Fetches a .torrent (through the VPN, with the site's cookies), following
/// redirects by hand so one that ends at a magnet link is caught.
pub async fn grab(http_no_redirect: &reqwest::Client, ix: Option<&Indexer>, link: &str) -> Result<Grabbed> {
    let mut url = link.to_owned();
    for _ in 0..6 {
        if url.starts_with("magnet:") {
            return Ok(Grabbed::Magnet(url));
        }
        let mut req = http_no_redirect.get(&url);
        if let Some(ix) = ix {
            if let Some(p) = &ix.pace {
                p.wait().await;
            }
            req = ix.prepare(req);
        }
        let res = req.send().await.map_err(|e| anyhow!("can't reach the site ({})", e.without_url()))?;
        if res.status().is_redirection() {
            let loc = res.headers().get("location").and_then(|l| l.to_str().ok()).context("redirect without an address")?;
            url = if loc.starts_with("magnet:") { loc.to_owned() } else { res.url().join(loc)?.to_string() };
            continue;
        }
        if !res.status().is_success() {
            bail!("the site answered HTTP {}", res.status().as_u16());
        }
        let bytes = res.bytes().await?;
        if bytes.first() != Some(&b'd') {
            let text = String::from_utf8_lossy(&bytes[..bytes.len().min(4000)]).to_string();
            if let Some(m) = text.find("magnet:?") {
                let end = text[m..].find(['"', '\'', '<', ' ']).map(|e| m + e).unwrap_or(text.len());
                return Ok(Grabbed::Magnet(html_escape_amp(&text[m..end])));
            }
            bail!("the site didn't send a .torrent file (maybe the sign-in ran out)");
        }
        return Ok(Grabbed::Torrent(bytes.to_vec()));
    }
    bail!("too many redirects")
}

fn html_escape_amp(s: &str) -> String {
    s.replace("&amp;", "&")
}

// ---------- HTML ----------

static HASH_IN_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[/=])([0-9A-Fa-f]{40})(?:[/&?.]|$)").unwrap());
static CONTAINS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#":contains\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*))\s*\)"#).unwrap());

/// A CSS selector with jQuery's :contains() taken out (checked by hand on the matches).
struct Sel {
    css: Option<Selector>,
    contains: Vec<String>,
}

fn sel(s: &str) -> Result<Sel> {
    let mut contains = Vec::new();
    let css = CONTAINS
        .replace_all(s, |c: &regex::Captures| {
            contains.push(c.get(1).or(c.get(2)).or(c.get(3)).map(|m| m.as_str().to_owned()).unwrap_or_default());
            ""
        })
        .into_owned();
    // `:has()` left empty by the removal means "has itself": drop it.
    let css = css.replace(":has()", "").trim().to_owned();
    let css = if css.is_empty() || css.ends_with(' ') || css.ends_with('>') { format!("{css}*") } else { css };
    let parsed = Selector::parse(&css).map_err(|e| anyhow!("bad selector {s}: {e:?}"))?;
    Ok(Sel { css: Some(parsed), contains })
}

pub(super) fn text_of(el: ElementRef) -> String {
    el.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn select_all<'a>(root: ElementRef<'a>, s: &str) -> Result<Vec<ElementRef<'a>>> {
    let sel = sel(s)?;
    let Some(css) = &sel.css else { return Ok(vec![root]) };
    Ok(root.select(css).filter(|e| sel.contains.iter().all(|c| text_of(*e).contains(c.as_str()))).collect())
}

pub(super) fn select_first<'a>(root: ElementRef<'a>, s: &str) -> Result<Option<ElementRef<'a>>> {
    Ok(select_all(root, s)?.into_iter().next())
}

fn matches(el: ElementRef, s: &str) -> bool {
    sel(s).ok().and_then(|x| x.css).is_some_and(|css| css.matches(&el))
}

/// Text of an element without the parts matching `remove`.
fn text_without(el: ElementRef, remove: Option<&str>) -> String {
    let Some(r) = remove.filter(|r| !r.is_empty()) else { return text_of(el) };
    let Ok(Sel { css: Some(css), .. }) = sel(r) else { return text_of(el) };
    let removed: Vec<_> = el.select(&css).map(|e| e.id()).collect();
    let mut parts = Vec::new();
    for node in el.descendants() {
        if let Some(t) = node.value().as_text()
            && !node.ancestors().any(|a| removed.contains(&a.id())) {
                parts.push(t.to_string());
            }
    }
    parts.join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn html_field(row: ElementRef, name: &str, f: &Field, vars: &Vars) -> Result<Option<String>> {
    let mut value = None;
    if let Some(t) = &f.text {
        value = Some(render(&scalar(t), vars));
    } else if f.selector.is_some() || f.case.is_some() {
        let sel_text = f.selector.as_deref().map(|s| render(s, vars)).unwrap_or_default();
        let el = if sel_text.is_empty() { Some(row) } else { select_first(row, &sel_text)? };
        if let Some(el) = el {
            if let Some(case) = &f.case {
                for (k, v) in case {
                    let k = scalar(k);
                    if k == "*" || matches(el, &k) || select_first(el, &k).ok().flatten().is_some() {
                        value = Some(render(&scalar(v), vars));
                        break;
                    }
                }
            } else if let Some(a) = &f.attribute {
                value = el.value().attr(a).map(str::to_owned);
            } else {
                value = Some(text_without(el, f.remove.as_deref()));
            }
        }
    }
    finish_field(name, f, value, vars)
}

pub(super) fn finish_field(name: &str, f: &Field, value: Option<String>, vars: &Vars) -> Result<Option<String>> {
    let value = value.map(|v| apply_filters(&f.filters, v.trim().to_owned(), vars).trim().to_owned());
    match value.filter(|v| !v.is_empty()) {
        Some(v) => Ok(Some(v)),
        None => {
            if let Some(d) = &f.default {
                return Ok(Some(render(&scalar(d), vars)));
            }
            if f.optional || name.starts_with('_') || !is_required(name) {
                Ok(None)
            } else {
                Err(anyhow!("field {name} missing"))
            }
        }
    }
}

/// Fields a row can't do without.
fn is_required(name: &str) -> bool {
    matches!(name, "title")
}

fn html_rows(ix: &Indexer, body: &str, vars: &Vars) -> Result<Vec<Release>> {
    let doc = Html::parse_document(body);
    let root = doc.root_element();
    for e in &ix.def.search.error {
        if let Some(s) = e.get("selector").map(scalar)
            && let Some(el) = select_first(root, &s)? {
                let msg = e.get("message").and_then(|m| m.get("text").or(m.get("selector"))).map(scalar).unwrap_or_else(|| text_of(el));
                bail!("the site says: {}", if msg.is_empty() { text_of(el) } else { msg });
            }
    }
    let rows_sel = render(&ix.def.search.rows.selector, vars);
    let rows = select_all(root, &rows_sel)?;
    let fields = ix.def.fields();
    let mut out = Vec::new();
    for row in rows {
        let mut v = vars.clone();
        let mut values: HashMap<String, String> = HashMap::new();
        let mut ok = true;
        for (name, f) in &fields {
            match html_field(row, name, f, &v) {
                Ok(Some(val)) => {
                    v.result.insert(name.clone(), val.clone());
                    values.insert(name.clone(), val);
                }
                Ok(None) => {}
                Err(_) => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            out.push(to_release(ix, &values));
        }
    }
    Ok(out)
}

// ---------- JSON ----------

static HAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":(has|not)\(([^)]*\)?)\)").unwrap());

/// `a.b[0].c` style paths ("$" is the whole document).
fn json_get<'a>(v: &'a J, path: &str) -> Option<&'a J> {
    let mut cur = v;
    let path = path.trim().trim_start_matches('$').trim_start_matches('.');
    if path.is_empty() {
        return Some(cur);
    }
    for part in path.split('.') {
        let (key, idx) = match part.find('[') {
            Some(i) => (&part[..i], Some(&part[i..])),
            None => (part, None),
        };
        if !key.is_empty() {
            cur = cur.get(key)?;
        }
        if let Some(idx) = idx {
            for n in idx.split(['[', ']']).filter(|s| !s.is_empty()) {
                cur = cur.get(n.parse::<usize>().ok()?)?;
            }
        }
    }
    Some(cur)
}

fn json_text(v: &J) -> Option<String> {
    match v {
        J::Null => None,
        J::String(s) => Some(s.clone()),
        J::Number(n) => Some(n.to_string()),
        J::Bool(b) => Some(b.to_string()),
        J::Array(a) => Some(a.iter().filter_map(json_text).collect::<Vec<_>>().join(",")),
        J::Object(_) => Some(v.to_string()),
    }
}

/// Row filters in a JSON selector: `:has(key)`, `:not(key)`, `:has(key:contains(text))`.
fn json_row_ok(row: &J, filters: &[(bool, String)]) -> bool {
    filters.iter().all(|(want, f)| {
        let hit = match f.split_once(":contains(") {
            Some((k, rest)) => {
                let needle = rest.trim_end_matches(')').trim_matches(['"', '\'']);
                json_get(row, k).and_then(json_text).is_some_and(|t| t.contains(needle))
            }
            None => json_get(row, f).is_some_and(|x| !x.is_null()),
        };
        hit == *want
    })
}

fn json_rows(ix: &Indexer, body: &str, vars: &Vars) -> Result<Vec<Release>> {
    let doc: J = serde_json::from_str(body.trim_start_matches('\u{feff}')).context("the site's reply isn't JSON")?;
    let rows_def = &ix.def.search.rows;
    let sel_text = render(&rows_def.selector, vars);
    let mut filters = Vec::new();
    let path = HAS
        .replace_all(&sel_text, |c: &regex::Captures| {
            filters.push((&c[1] == "has", c[2].to_owned()));
            ""
        })
        .into_owned();
    let Some(found) = json_get(&doc, &path) else {
        return Ok(Vec::new());
    };
    let rows: Vec<&J> = match found {
        J::Array(a) => a.iter().collect(),
        J::Object(o) if path.trim().is_empty() || path.trim() == "$" => vec![found].into_iter().chain(std::iter::empty()).filter(|_| !o.is_empty()).collect(),
        other => vec![other],
    };
    let fields = ix.def.fields();
    let mut out = Vec::new();
    for row in rows.into_iter().filter(|r| json_row_ok(r, &filters)) {
        // `multiple`: each entry of row[attribute] is a row of its own, with `..x` reading the parent.
        let subs: Vec<(&J, Option<&J>)> = if rows_def.multiple && !rows_def.attribute.is_empty() {
            match row.get(&rows_def.attribute) {
                Some(J::Array(a)) => a.iter().map(|s| (s, Some(row))).collect(),
                _ => continue,
            }
        } else {
            vec![(row, None)]
        };
        for (r, parent) in subs {
            let mut v = vars.clone();
            let mut values = HashMap::new();
            let mut ok = true;
            for (name, f) in &fields {
                let raw = if let Some(t) = &f.text {
                    Some(render(&scalar(t), &v))
                } else if let Some(s) = &f.selector {
                    let s = render(s, &v);
                    let (src, s) = match (s.strip_prefix(".."), parent) {
                        (Some(rest), Some(p)) => (p, rest.to_owned()),
                        _ => (r, s),
                    };
                    let got = json_get(src, &s);
                    match (&f.case, got.and_then(json_text)) {
                        (Some(case), Some(val)) => case.iter().find(|(k, _)| scalar(k) == val || scalar(k) == "*").map(|(_, out)| render(&scalar(out), &v)),
                        (_, val) => val,
                    }
                } else {
                    None
                };
                match finish_field(name, f, raw, &v) {
                    Ok(Some(val)) => {
                        v.result.insert(name.clone(), val.clone());
                        values.insert(name.clone(), val);
                    }
                    Ok(None) => {}
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                out.push(to_release(ix, &values));
            }
        }
    }
    Ok(out)
}

fn int(s: Option<&String>) -> Option<i64> {
    let s = s?.replace([',', ' '], "");
    s.parse::<i64>().ok().or_else(|| s.parse::<f64>().ok().map(|f| f as i64))
}

fn to_release(ix: &Indexer, v: &HashMap<String, String>) -> Release {
    let size = v.get("size").map(|s| if s.chars().all(|c| c.is_ascii_digit()) { s.parse().unwrap_or(0) } else { filters::parse_size(s) }).unwrap_or(0);
    let date = v.get("date").and_then(|d| filters::parse_any_date(d).or_else(|| filters::fuzzy_date(d))).map(|d| d.to_rfc3339());
    let imdb = v.get("imdb").or(v.get("imdbid")).map(|i| i.trim().to_owned()).filter(|i| !i.is_empty() && i != "0").map(|i| if i.starts_with("tt") { i } else { format!("tt{i:0>7}") });
    Release {
        title: filters::html_decode(v.get("title").map(String::as_str).unwrap_or("")).trim().to_owned(),
        details: v.get("details").or(v.get("comments")).cloned(),
        download: v.get("download").cloned(),
        magnet: v.get("magnet").cloned().filter(|m| m.starts_with("magnet:")),
        infohash: v.get("infohash").cloned(),
        size,
        seeders: int(v.get("seeders")),
        leechers: int(v.get("leechers")),
        date,
        categories: v.get("category").map(|c| ix.release_categories(c)).unwrap_or_default(),
        imdb,
        ..Default::default()
    }
}

/// Follows a definition's download block: reads the real link from the details page.
pub async fn resolve(http: &reqwest::Client, ix: &Indexer, r: &Release) -> Result<Release> {
    let Some(dl) = &ix.def.download else { return Ok(r.clone()) };
    let page = r.download.clone().or(r.details.clone()).context("no page to read the download link from")?;
    let (_, body) = ix.page(http.get(&page)).await?;
    let doc = Html::parse_document(&body);
    let mut vars = ix.vars("", &Query::default(), &[]);
    vars.result.insert("title".into(), r.title.clone());
    let base = url::Url::parse(&page)?;
    for f in &dl.selectors {
        let Some(s) = &f.selector else { continue };
        if let Some(el) = select_first(doc.root_element(), &render(s, &vars))? {
            let raw = match &f.attribute { Some(a) => el.value().attr(a).map(str::to_owned), None => Some(text_of(el)) };
            if let Ok(Some(link)) = finish_field("download", f, raw, &vars) {
                let mut out = r.clone();
                out.needs_resolve = false;
                out.download = Some(link);
                fix_links(&mut out, &base);
                return Ok(out);
            }
        }
    }
    bail!("couldn't find the download link on {page}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indexer(yaml: &str) -> Indexer {
        let def = Definition::parse(yaml).unwrap();
        let settings = def.defaults();
        Indexer { id: 1, name: def.name.clone(), def, settings, session: None, pace: None, debug: false, flare: None, clearance: Default::default() }
    }

    const HTML_DEF: &str = r#"
id: test
name: Test
links: [https://example.org/]
caps:
  categorymappings:
    - {id: 1, cat: Movies, desc: "Movies"}
    - {id: 2, cat: TV/HD, desc: "TV"}
  modes: {search: [q], tv-search: [q, season, ep]}
settings:
  - {name: sort, type: select, default: date, options: {date: created}}
search:
  paths:
    - path: "search/{{ .Keywords }}/{{ .Config.sort }}/"
  rows:
    selector: table > tbody > tr:has(a[href^="magnet:"])
  fields:
    title:
      selector: td.name a
    category:
      selector: td.cat
    download:
      selector: a[href^="magnet:"]
      attribute: href
    size:
      selector: td.size
    seeders:
      selector: td.seed
      filters:
        - name: replace
          args: [",", ""]
    date:
      text: "{{ .Result.title }}"
      optional: true
      filters:
        - name: regexp
          args: "(\\d{4})"
"#;

    #[test]
    fn html_rows_and_fields() {
        let ix = indexer(HTML_DEF);
        let html = r#"<table><tbody>
          <tr><td class="cat">2</td><td class="name"><a href="/t/1">Show S01E02 1080p WEB</a></td><td class="size">1.5 GB</td><td class="seed">1,204</td><td><a href="magnet:?xt=urn:btih:ABCDEFABCDEFABCDEFABCDEFABCDEFABCDEFABCD&dn=x">m</a></td></tr>
          <tr><td class="name">header row without magnet</td></tr>
        </tbody></table>"#;
        let rows = html_rows(&ix, html, &ix.vars("show", &Query::default(), &[])).unwrap();
        assert_eq!(rows.len(), 1);
        let mut r = rows[0].clone();
        fix_links(&mut r, &url::Url::parse("https://example.org/").unwrap());
        assert_eq!(r.title, "Show S01E02 1080p WEB");
        assert_eq!(r.size, 1_610_612_736);
        assert_eq!(r.seeders, Some(1204));
        assert_eq!(r.categories, vec![5040]);
        assert_eq!(r.infohash.as_deref(), Some("abcdefabcdefabcdefabcdefabcdefabcdefabcd"));
        assert_eq!(ix.site_categories(&[5000]), vec!["2".to_owned()]);
    }

    #[test]
    fn json_rows_with_filters() {
        let ix = indexer(
            r#"
id: j
name: J
links: [https://api.example.org/]
caps: {categorymappings: [{id: 201, cat: Movies, desc: Movies}], modes: {search: [q]}}
search:
  paths: [{path: "q.php", response: {type: json}}]
  rows: {selector: "$"}
  fields:
    _id: {selector: id}
    title: {selector: name}
    infohash: {selector: info_hash}
    size: {selector: size}
    category: {selector: category}
    details: {text: "{{ .Config.sitelink }}d?id={{ .Result._id }}"}
"#,
        );
        let body = r#"[{"id":"7","name":"Dune 2021 2160p","info_hash":"ABCDEFABCDEFABCDEFABCDEFABCDEFABCDEFABCD","size":"1000","category":"201"},
                       {"id":"0","name":"No results returned","info_hash":"0000000000000000000000000000000000000000","size":"0","category":"0"}]"#;
        let mut rows = json_rows(&ix, body, &ix.vars("dune", &Query::default(), &[])).unwrap();
        let base = url::Url::parse(&ix.base_url()).unwrap();
        rows.iter_mut().for_each(|r| fix_links(r, &base));
        assert_eq!(rows[0].details.as_deref(), Some("https://api.example.org/d?id=7"));
        assert_eq!(rows[0].categories, vec![2000]);
        assert!(rows[0].magnet.as_deref().unwrap().starts_with("magnet:?xt=urn:btih:abcdef"));
        assert!(rows[1].infohash.is_none(), "all-zero hash is no hash");
    }

    #[test]
    fn contains_selector() {
        let doc = Html::parse_document(r#"<div><p>alpha</p><p>beta two</p></div>"#);
        let got = select_all(doc.root_element(), "p:contains(\"beta\")").unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(keywords_for(&Query { keywords: "Show".into(), mode: "tv-search".into(), season: Some(1), episode: Some(2), ..Default::default() }), "Show S01E02");
    }
}
