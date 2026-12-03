//! Torrentio (the Stremio add-on's public index of many torrent sites):
//! answers in about a second with releases for an IMDb id, where a live
//! search of the indexers takes ten seconds or more. Only a list of
//! releases is fetched here (through the VPN, like every indexer); playing
//! one goes through Premiumize or qBittorrent as for any other release.

use super::engine::Release;
use crate::AppState;
use serde_json::Value;
use std::sync::LazyLock;
use std::time::Duration;

/// One client per proxy address (the setting can change while running).
static HTTP: LazyLock<std::sync::Mutex<Option<(String, reqwest::Client)>>> = LazyLock::new(Default::default);

fn client(state: &AppState) -> anyhow::Result<reqwest::Client> {
    let proxy = state.settings.text("vpn.proxy_url");
    let mut slot = HTTP.lock().unwrap();
    if let Some((_, c)) = slot.as_ref().filter(|(p, _)| *p == proxy) {
        return Ok(c.clone());
    }
    let c = reqwest::Client::builder().proxy(super::vpn_proxy(state)?).user_agent(super::USER_AGENT).timeout(Duration::from_secs(8)).build()?;
    *slot = Some((proxy, c.clone()));
    Ok(c)
}

/// Releases for a movie, or an episode (season and episode numbers).
pub async fn search(state: &AppState, imdb: &str, episode: Option<(i64, i64)>) -> anyhow::Result<Vec<Release>> {
    let base = state.settings.text("indexers.torrentio_url");
    let base = base.trim().trim_end_matches('/');
    if base.is_empty() || !imdb.starts_with("tt") {
        return Ok(Vec::new());
    }
    let url = match episode {
        Some((s, e)) => format!("{base}/stream/series/{imdb}:{s}:{e}.json"),
        None => format!("{base}/stream/movie/{imdb}.json"),
    };
    let v: Value = client(state)?.get(&url).send().await?.error_for_status()?.json().await?;
    Ok(v.get("streams").and_then(Value::as_array).into_iter().flatten().filter_map(release_of).collect())
}

/// One Torrentio stream: `title` is "Release.Name\n[file in a pack\n]👤 12 💾 4.5 GB ⚙️ ThePirateBay".
pub fn release_of(s: &Value) -> Option<Release> {
    let hash = s.get("infoHash").and_then(Value::as_str)?.to_lowercase();
    let text = s.get("title").and_then(Value::as_str).unwrap_or_default();
    let mut lines = text.lines();
    let name = lines.next().unwrap_or_default().trim().to_owned();
    if name.is_empty() {
        return None;
    }
    let info = text.lines().find(|l| l.contains('👤') || l.contains('💾')).unwrap_or_default();
    let after = |mark: &str| info.split(mark).nth(1).map(|x| x.trim().split(['👤', '💾', '⚙']).next().unwrap_or_default().trim().to_owned());
    let seeders = after("👤").and_then(|x| x.split_whitespace().next().and_then(|n| n.parse().ok()));
    let size = after("💾").map(|x| size_of(&x)).unwrap_or(0);
    let site = after("⚙️").or_else(|| after("⚙")).map(|x| x.trim_start_matches('\u{fe0f}').trim().to_owned()).unwrap_or_default();
    let dn: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
    Some(Release {
        indexer_id: 0,
        indexer: if site.is_empty() { "Torrentio".into() } else { format!("Torrentio · {site}") },
        title: name,
        magnet: Some(format!("magnet:?xt=urn:btih:{hash}&dn={dn}")),
        infohash: Some(hash),
        size,
        seeders,
        ..Default::default()
    })
}

/// "4.5 GB", "700 MB" → bytes.
fn size_of(s: &str) -> u64 {
    let mut it = s.split_whitespace();
    let n: f64 = it.next().and_then(|n| n.replace(',', ".").parse().ok()).unwrap_or(0.0);
    let mult = match it.next().unwrap_or("").to_uppercase().as_str() {
        "TB" => 1e12,
        "GB" => 1e9,
        "MB" => 1e6,
        "KB" => 1e3,
        _ => 1.0,
    };
    (n * mult) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_stream() {
        let v: Value = serde_json::json!({
            "name": "Torrentio\n4k HDR",
            "title": "The.Show.S01E02.2160p.WEB-DL.DDP5.1.HDR.H.265-GRP\n👤 45 💾 4.52 GB ⚙️ ThePirateBay",
            "infoHash": "ABCDEF0123456789ABCDEF0123456789ABCDEF01",
            "fileIdx": 0
        });
        let r = release_of(&v).unwrap();
        assert_eq!(r.title, "The.Show.S01E02.2160p.WEB-DL.DDP5.1.HDR.H.265-GRP");
        assert_eq!(r.seeders, Some(45));
        assert_eq!(r.size, 4_520_000_000);
        assert_eq!(r.indexer, "Torrentio · ThePirateBay");
        assert_eq!(r.infohash.as_deref(), Some("abcdef0123456789abcdef0123456789abcdef01"));
        assert!(r.magnet.unwrap().starts_with("magnet:?xt=urn:btih:abcdef"));
        // A pack: the file name is on the second line.
        let p = release_of(&serde_json::json!({ "title": "Show.S01.1080p\nShow.S01E02.mkv\n👤 7 💾 700 MB ⚙️ 1337x", "infoHash": "aa" })).unwrap();
        assert_eq!((p.title.as_str(), p.seeders, p.size), ("Show.S01.1080p", Some(7), 700_000_000));
    }
}
