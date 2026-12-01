//! Generic Torznab indexers (any Torznab URL + API key: Jackett, a remote
//! Prowlarr, a tracker's own feed).

use super::engine::{keywords_for, Query, Release};
use anyhow::{bail, Result};
use regex::Regex;
use std::sync::LazyLock;

pub struct Torznab {
    pub id: i64,
    pub name: String,
    /// Base URL; "/api" is added unless it already ends in it.
    pub url: String,
    pub api_key: String,
}

static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<item>(.*?)</item>").unwrap());
static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<(?:torznab|newznab):attr\s+name="([^"]+)"\s+value="([^"]*)""#).unwrap());
static ERROR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<error\s+code="(\d+)"\s+description="([^"]*)""#).unwrap());

fn tag(block: &str, name: &str) -> Option<String> {
    let re = Regex::new(&format!(r"(?s)<{name}(?:\s[^>]*)?>(.*?)</{name}>")).ok()?;
    let v = re.captures(block)?.get(1)?.as_str().trim();
    let v = v.strip_prefix("<![CDATA[").and_then(|x| x.strip_suffix("]]>")).unwrap_or(v);
    Some(super::filters::html_decode(v))
}

fn enclosure(block: &str) -> Option<String> {
    let re = Regex::new(r#"<enclosure[^>]*\surl="([^"]+)""#).ok()?;
    Some(super::filters::html_decode(re.captures(block)?.get(1)?.as_str()))
}

/// Parses a Torznab RSS reply into releases.
pub fn parse(ix_id: i64, name: &str, xml: &str) -> Result<Vec<Release>> {
    if let Some(e) = ERROR.captures(xml) {
        bail!("the indexer says: {} (code {})", &e[2], &e[1]);
    }
    let mut out = Vec::new();
    for c in ITEM.captures_iter(xml) {
        let b = &c[1];
        let attrs: Vec<(String, String)> = ATTR.captures_iter(b).map(|a| (a[1].to_owned(), super::filters::html_decode(&a[2]))).collect();
        let attr = |k: &str| attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        let link = tag(b, "link").or_else(|| enclosure(b));
        let (magnet, download) = match (attr("magneturl"), link) {
            (Some(m), d) => (Some(m), d.filter(|d| !d.starts_with("magnet:"))),
            (None, Some(d)) if d.starts_with("magnet:") => (Some(d), None),
            (None, d) => (None, d),
        };
        let infohash = attr("infohash").map(|h| h.to_lowercase()).or_else(|| magnet.as_deref().and_then(crate::premiumize::magnet_hash));
        let mut r = Release {
            indexer_id: ix_id,
            indexer: name.to_owned(),
            title: tag(b, "title").unwrap_or_default(),
            details: tag(b, "comments").or_else(|| tag(b, "guid").filter(|g| g.starts_with("http"))),
            download,
            magnet,
            infohash,
            size: attr("size").or_else(|| tag(b, "size")).and_then(|s| s.parse().ok()).unwrap_or(0),
            seeders: attr("seeders").and_then(|s| s.parse().ok()),
            leechers: attr("peers").and_then(|p| p.parse::<i64>().ok()).map(|p| p - attr("seeders").and_then(|s| s.parse().ok()).unwrap_or(0)).map(|l| l.max(0)),
            date: tag(b, "pubDate").and_then(|d| chrono::DateTime::parse_from_rfc2822(&d).ok()).map(|d| d.to_rfc3339()),
            categories: attrs.iter().filter(|(n, _)| n == "category").filter_map(|(_, v)| v.parse().ok()).collect(),
            imdb: attr("imdbid").or(attr("imdb")).filter(|i| !i.is_empty() && i != "0").map(|i| if i.starts_with("tt") { i } else { format!("tt{i:0>7}") }),
            needs_resolve: false,
        };
        if r.magnet.is_none() {
            if let Some(h) = &r.infohash {
                r.magnet = Some(format!("magnet:?xt=urn:btih:{h}&dn={}", url::form_urlencoded::byte_serialize(r.title.as_bytes()).collect::<String>()));
            }
        }
        if !r.title.is_empty() {
            out.push(r);
        }
    }
    Ok(out)
}

pub async fn search(http: &reqwest::Client, ix: &Torznab, q: &Query) -> Result<Vec<Release>> {
    let base = ix.url.trim_end_matches('/');
    let api = if base.ends_with("/api") { base.to_owned() } else { format!("{base}/api") };
    let t = match q.mode.as_str() {
        "tv-search" => "tvsearch",
        "movie-search" => "movie",
        _ => "search",
    };
    let mut params: Vec<(&str, String)> = vec![("t", t.to_owned()), ("apikey", ix.api_key.clone())];
    // Plain search with S01E02 in the words: every Torznab server understands it.
    let words = if t == "search" { keywords_for(q) } else { q.keywords.clone() };
    if !words.is_empty() {
        params.push(("q", words));
    }
    if let Some(s) = q.season.filter(|_| t == "tvsearch") {
        params.push(("season", s.to_string()));
    }
    if let Some(e) = q.episode.filter(|_| t == "tvsearch") {
        params.push(("ep", e.to_string()));
    }
    if !q.categories.is_empty() {
        params.push(("cat", q.categories.iter().map(u32::to_string).collect::<Vec<_>>().join(",")));
    }
    let res = http.get(&api).query(&params).send().await.map_err(|e| anyhow::anyhow!("can't reach the indexer ({})", e.without_url()))?;
    if !res.status().is_success() {
        bail!("the indexer answered HTTP {}", res.status().as_u16());
    }
    parse(ix.id, &ix.name, &res.text().await?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_torznab() {
        let xml = r#"<?xml version="1.0"?><rss><channel>
          <item><title>Show S01E02 1080p WEB-DL</title><guid>https://x/t/1</guid><link>https://x/dl/1.torrent</link>
            <comments>https://x/t/1</comments><pubDate>Mon, 01 Dec 2025 10:00:00 +0000</pubDate>
            <torznab:attr name="seeders" value="12"/><torznab:attr name="peers" value="15"/>
            <torznab:attr name="infohash" value="ABCDEFABCDEFABCDEFABCDEFABCDEFABCDEFABCD"/><torznab:attr name="size" value="1500000000"/>
            <torznab:attr name="category" value="5040"/></item>
        </channel></rss>"#;
        let r = super::parse(3, "T", xml).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].seeders, Some(12));
        assert_eq!(r[0].leechers, Some(3));
        assert_eq!(r[0].size, 1_500_000_000);
        assert_eq!(r[0].categories, vec![5040]);
        assert!(r[0].magnet.as_deref().unwrap().contains("abcdef"));
        assert_eq!(r[0].download.as_deref(), Some("https://x/dl/1.torrent"));
        assert!(super::parse(1, "T", r#"<error code="100" description="Invalid API Key"/>"#).is_err());
    }
}
