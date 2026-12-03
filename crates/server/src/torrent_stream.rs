//! Streaming a torrent while qBittorrent downloads it: sequential order,
//! first and last pieces first, only the file being watched. Reads wait for
//! the pieces they need (the file is sparse until then; unwritten parts read
//! as zeros), using qBittorrent's piece map.

use crate::AppState;
use anyhow::{anyhow, bail, Context, Result};
use axum::body::Body;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use matinee_core::SourceRef;
use serde_json::Value;
use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

/// qBittorrent category for torrents Matinee streams. Removed with their files
/// once nothing has played them for `qbit.stream_keep_minutes` (`sweep`).
pub const CATEGORY: &str = "Matinee streams";

/// When each streamed torrent was last read (by hash).
fn last_used() -> &'static std::sync::Mutex<std::collections::HashMap<String, Instant>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Instant>>> = std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

/// A stream read from this torrent just now.
pub fn note_use(hash: &str) {
    last_used().lock().unwrap().insert(hash.to_lowercase(), Instant::now());
}

/// Removes streamed torrents (and their files) nothing has played for a
/// while, so streaming never fills the drive. Torrents in any other category
/// (chosen for downloading) are never touched. One unknown since this server
/// started counts from the start, so a restart never removes one in use.
pub async fn sweep(state: &AppState) -> Result<String> {
    if state.settings.text("qbit.url").trim().is_empty() {
        return Ok("qBittorrent isn't set up".into());
    }
    static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let started = *STARTED.get_or_init(Instant::now);
    let keep = Duration::from_secs(state.settings.number("qbit.stream_keep_minutes").max(5) as u64 * 60);
    let enc: String = url::form_urlencoded::byte_serialize(CATEGORY.as_bytes()).collect();
    let list = state.qbit.get_json(state, "torrents/info", Some(&format!("category={enc}"))).await?;
    let playing: std::collections::HashSet<String> = state.sessions.torrent_hashes().into_iter().collect();
    let mut gone = Vec::new();
    for t in list.as_array().into_iter().flatten() {
        let hash = t.get("hash").and_then(serde_json::Value::as_str).unwrap_or_default().to_lowercase();
        if hash.is_empty() || t.get("category").and_then(serde_json::Value::as_str) != Some(CATEGORY) || playing.contains(&hash) {
            continue;
        }
        let since = last_used().lock().unwrap().get(&hash).copied().unwrap_or(started);
        if since.elapsed() < keep {
            continue;
        }
        state.qbit.post_form(state, "torrents/delete", &[("hashes", hash.as_str()), ("deleteFiles", "true")]).await?;
        last_used().lock().unwrap().remove(&hash);
        gone.push(t.get("name").and_then(serde_json::Value::as_str).unwrap_or(&hash).to_owned());
    }
    Ok(match gone.len() {
        0 => "nothing to remove".into(),
        1 => format!("removed {}", gone[0]),
        n => format!("removed {n} streamed torrents"),
    })
}

const VIDEO_EXT: &[&str] = &["mkv", "mp4", "m4v", "avi", "webm", "ts", "m2ts", "mov", "wmv", "mpg"];

/// The file being streamed and where its bytes sit in the torrent.
pub struct TorrentFile {
    pub hash: String,
    pub index: usize,
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    /// Byte offset of this file within the whole torrent.
    pub offset: u64,
    pub piece_size: u64,
    pieces: Mutex<(Option<Instant>, Vec<u8>)>,
}

impl TorrentFile {
    /// qBittorrent's piece states (0 missing, 1 downloading, 2 done), at most a second old.
    async fn pieces(&self, state: &AppState) -> Result<Vec<u8>> {
        {
            let p = self.pieces.lock().unwrap();
            if p.0.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) {
                return Ok(p.1.clone());
            }
        }
        let v = state.qbit.get_json(state, "torrents/pieceStates", Some(&format!("hash={}", self.hash))).await?;
        let states: Vec<u8> = v.as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect()).unwrap_or_default();
        *self.pieces.lock().unwrap() = (Some(Instant::now()), states.clone());
        Ok(states)
    }

    /// Whether bytes [from, to) of the file are on disk.
    async fn have(&self, state: &AppState, from: u64, to: u64) -> Result<bool> {
        if to <= from {
            return Ok(true);
        }
        let first = ((self.offset + from) / self.piece_size) as usize;
        let last = ((self.offset + to - 1) / self.piece_size) as usize;
        let p = self.pieces(state).await?;
        Ok(p.len() > last && p[first..=last].iter().all(|s| *s == 2))
    }

    /// How much of the file is on disk, as a fraction.
    pub async fn progress(&self, state: &AppState) -> f64 {
        let Ok(p) = self.pieces(state).await else { return 0.0 };
        let first = (self.offset / self.piece_size) as usize;
        let last = ((self.offset + self.size.max(1) - 1) / self.piece_size) as usize;
        let range = p.get(first..=last.min(p.len().saturating_sub(1))).unwrap_or(&[]);
        if range.is_empty() { 0.0 } else { range.iter().filter(|s| **s == 2).count() as f64 / range.len() as f64 }
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Adds (or reuses) the torrent, waits for its file list, and picks the file to play.
pub async fn start(state: &AppState, src: &SourceRef, episode: Option<(i64, i64)>) -> Result<Arc<TorrentFile>> {
    let link = src.magnet.clone().or(src.download.clone()).context("that release has no link")?;
    // A .torrent link: fetch it ourselves (through the VPN), so we know its hash and
    // see failures; sites sometimes redirect to a magnet instead.
    let (link, file) = if link.starts_with("magnet:") { (link, None) } else { fetch_torrent(state, &link).await? };
    let mut hash = src.infohash.clone().or_else(|| crate::premiumize::magnet_hash(&link)).or_else(|| file.as_deref().and_then(info_hash));
    let tag = format!("matinee-{}", &crate::auth::new_token()[..10].to_lowercase());

    let exists = match &hash {
        Some(h) => state.qbit.get_json(state, "torrents/info", Some(&format!("hashes={h}"))).await?.as_array().is_some_and(|a| !a.is_empty()),
        None => false,
    };
    if !exists {
        let fields = [("category", CATEGORY), ("tags", tag.as_str()), ("sequentialDownload", "true"), ("firstLastPiecePrio", "true")];
        match &file {
            Some(bytes) => add_torrent_file(state, bytes, &fields).await.context("qBittorrent wouldn't take the .torrent")?,
            None => {
                let mut form = vec![("urls", link.as_str())];
                form.extend(fields);
                state.qbit.post_form(state, "torrents/add", &form).await.context("qBittorrent wouldn't take it")?;
            }
        }
    }

    // Wait for the torrent (found by hash, or by our tag for .torrent links) and its metadata.
    let deadline = Instant::now() + Duration::from_secs(90);
    let info = loop {
        let q = match &hash {
            Some(h) => format!("hashes={h}"),
            None => format!("tag={tag}"),
        };
        let list = state.qbit.get_json(state, "torrents/info", Some(&q)).await?;
        if let Some(t) = list.as_array().and_then(|a| a.first()).cloned() {
            hash.get_or_insert_with(|| s(&t, "hash"));
            let has_meta = t.get("has_metadata").and_then(Value::as_bool).unwrap_or(false) || t.get("total_size").and_then(Value::as_i64).unwrap_or(0) > 0;
            if has_meta {
                break t;
            }
        }
        if Instant::now() > deadline {
            bail!("no peers sent the torrent's file list in 90 seconds; try another release");
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    };
    let hash = hash.unwrap_or_else(|| s(&info, "hash"));

    // Make sure it streams: sequential, first/last pieces first, running.
    if !info.get("seq_dl").and_then(Value::as_bool).unwrap_or(false) {
        state.qbit.post_form(state, "torrents/toggleSequentialDownload", &[("hashes", &hash)]).await?;
    }
    if !info.get("f_l_piece_prio").and_then(Value::as_bool).unwrap_or(false) {
        state.qbit.post_form(state, "torrents/toggleFirstLastPiecePrio", &[("hashes", &hash)]).await?;
    }
    // Force-start: skips qBittorrent's queue (a stream can't wait for a free slot).
    let _ = state.qbit.post_form(state, "torrents/start", &[("hashes", &hash)]).await;
    let _ = state.qbit.post_form(state, "torrents/setForceStart", &[("hashes", &hash), ("value", "true")]).await;

    let files = state.qbit.get_json(state, "torrents/files", Some(&format!("hash={hash}"))).await?;
    let files = files.as_array().cloned().unwrap_or_default();
    let name_of = |f: &Value| s(f, "name");
    let is_video = |f: &Value| name_of(f).rsplit('.').next().is_some_and(|x| VIDEO_EXT.contains(&x.to_lowercase().as_str())) && !name_of(f).to_lowercase().contains("sample");
    let size_of = |f: &Value| f.get("size").and_then(Value::as_u64).unwrap_or(0);
    let pick = match episode {
        Some((season, number)) => files
            .iter()
            .filter(|f| is_video(f))
            .find(|f| crate::library::scan::episode_number(name_of(f).rsplit('/').next().unwrap_or("")) == Some((season, number)))
            .or_else(|| {
                let v: Vec<&Value> = files.iter().filter(|f| is_video(f)).collect();
                if v.len() == 1 { v.first().copied() } else { None }
            })
            .ok_or_else(|| anyhow!("S{season:02}E{number:02} isn't in that release"))?,
        None => files.iter().filter(|f| is_video(f)).max_by_key(|f| size_of(f)).ok_or_else(|| anyhow!("no video in that release"))?,
    };
    let index = pick.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;

    // Only this file: the others get "don't download" (unless it was already being downloaded whole).
    if !exists {
        let others: Vec<String> = files.iter().filter_map(|f| f.get("index").and_then(Value::as_u64)).filter(|i| *i as usize != index).map(|i| i.to_string()).collect();
        if !others.is_empty() {
            state.qbit.post_form(state, "torrents/filePrio", &[("hash", &hash), ("id", &others.join("|")), ("priority", "0")]).await?;
        }
        state.qbit.post_form(state, "torrents/filePrio", &[("hash", &hash), ("id", &index.to_string()), ("priority", "7")]).await?;
    }

    let props = state.qbit.get_json(state, "torrents/properties", Some(&format!("hash={hash}"))).await?;
    let piece_size = props.get("piece_size").and_then(Value::as_u64).filter(|p| *p > 0).context("qBittorrent didn't say the piece size")?;
    // Files are laid end to end in index order.
    let offset: u64 = files.iter().filter(|f| f.get("index").and_then(Value::as_u64).is_some_and(|i| (i as usize) < index)).map(size_of).sum();
    let save = s(&props, "save_path");
    let qb_path = format!("{}/{}", save.trim_end_matches('/'), name_of(pick));
    let path = PathBuf::from(crate::library::import::map_path(state, &qb_path));
    tracing::info!("streaming torrent {hash} file {index} ({}) from {}", name_of(pick), path.display());
    note_use(&hash);
    Ok(Arc::new(TorrentFile { hash, index, name: name_of(pick), path, size: size_of(pick), offset, piece_size, pieces: Mutex::new((None, Vec::new())) }))
}

/// Downloads a .torrent through the VPN proxy. Returns a magnet instead when the site redirects to one.
async fn fetch_torrent(state: &AppState, url: &str) -> Result<(String, Option<Vec<u8>>)> {
    let http = reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(state.settings.text("vpn.proxy_url"))?)
        .user_agent(crate::indexers::USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()?;
    let mut url = url.to_owned();
    for _ in 0..6 {
        let res = http.get(&url).send().await.map_err(|e| anyhow!("can't fetch the .torrent ({})", e.without_url()))?;
        if res.status().is_redirection() {
            let to = res.headers().get(header::LOCATION).and_then(|l| l.to_str().ok()).context("redirect without a target")?.to_owned();
            if to.starts_with("magnet:") {
                return Ok((to, None));
            }
            url = reqwest::Url::parse(&url)?.join(&to)?.to_string();
            continue;
        }
        if !res.status().is_success() {
            bail!("the site answered HTTP {} for the .torrent", res.status().as_u16());
        }
        let bytes = res.bytes().await?.to_vec();
        if !bytes.starts_with(b"d") {
            bail!("that link didn't give a .torrent file");
        }
        return Ok((url, Some(bytes)));
    }
    bail!("too many redirects fetching the .torrent")
}

pub(crate) async fn add_torrent_file(state: &AppState, torrent: &[u8], fields: &[(&str, &str)]) -> Result<()> {
    let boundary = format!("----matinee{}", crate::auth::new_token()[..16].to_owned());
    let mut body: Vec<u8> = Vec::new();
    for (k, v) in fields {
        body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
    }
    body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"torrents\"; filename=\"stream.torrent\"\r\nContent-Type: application/x-bittorrent\r\n\r\n").as_bytes());
    body.extend(torrent);
    body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
    state
        .qbit
        .call(state, reqwest::Method::POST, "torrents/add", None, Some((body.into(), format!("multipart/form-data; boundary={boundary}"))))
        .await?
        .ok("torrents/add")?;
    Ok(())
}

/// The info hash of a .torrent: SHA-1 of its bencoded `info` dictionary.
pub fn info_hash(torrent: &[u8]) -> Option<String> {
    use sha1::Digest;
    // Walks bencode just far enough to find where each value ends.
    fn skip(b: &[u8], i: usize) -> Option<usize> {
        match *b.get(i)? {
            b'i' => Some(i + b[i..].iter().position(|c| *c == b'e')? + 1),
            b'l' | b'd' => {
                let mut j = i + 1;
                while *b.get(j)? != b'e' {
                    j = skip(b, j)?;
                }
                Some(j + 1)
            }
            b'0'..=b'9' => {
                let colon = i + b[i..].iter().position(|c| *c == b':')?;
                let len: usize = std::str::from_utf8(&b[i..colon]).ok()?.parse().ok()?;
                Some(colon + 1 + len)
            }
            _ => None,
        }
    }
    if torrent.first() != Some(&b'd') {
        return None;
    }
    let mut i = 1;
    while *torrent.get(i)? != b'e' {
        let key_end = skip(torrent, i)?;
        let key = &torrent[i..key_end];
        let value_end = skip(torrent, key_end)?;
        if key.ends_with(b":info") && key.starts_with(b"4") {
            return Some(hex::encode(sha1::Sha1::digest(&torrent[key_end..value_end])));
        }
        i = value_end;
    }
    None
}

/// Status for the player while a torrent starts.
pub async fn status(state: &AppState, hash: &str) -> Result<Value> {
    let list = state.qbit.get_json(state, "torrents/info", Some(&format!("hashes={hash}"))).await?;
    let t = list.as_array().and_then(|a| a.first()).cloned().unwrap_or(Value::Null);
    if t.is_null() {
        return Ok(serde_json::json!({ "found": false }));
    }
    Ok(serde_json::json!({
        "found": true,
        "state": s(&t, "state"),
        "metadata": t.get("has_metadata").and_then(Value::as_bool).unwrap_or(false),
        "peers": t.get("num_seeds").and_then(Value::as_i64).unwrap_or(0) + t.get("num_leechs").and_then(Value::as_i64).unwrap_or(0),
        "seeds": t.get("num_seeds").and_then(Value::as_i64).unwrap_or(0),
        "speed": t.get("dlspeed").and_then(Value::as_i64).unwrap_or(0),
        "progress": t.get("progress").and_then(Value::as_f64).unwrap_or(0.0),
    }))
}

pub(crate) fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().map(|x| x.to_lowercase()).as_deref() {
        Some("mp4" | "m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("avi") => "video/x-msvideo",
        Some("ts" | "m2ts") => "video/mp2t",
        Some("mov") => "video/quicktime",
        _ => "application/octet-stream",
    }
}

/// "bytes=a-b" / "bytes=a-" / "bytes=-n" → [start, end] inclusive.
pub(crate) fn parse_range(h: &str, size: u64) -> Option<(u64, u64)> {
    let r = h.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = r.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            (size.saturating_sub(n), size - 1)
        }
        (a, "") => (a.parse().ok()?, size - 1),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(size - 1)),
    };
    (start <= end && end < size).then_some((start, end))
}

const CHUNK: u64 = 256 * 1024;

/// Serves the file with byte ranges; each chunk waits (up to two minutes) for its pieces.
pub fn serve(state: AppState, file: Arc<TorrentFile>, headers: &HeaderMap, touch: impl Fn() + Send + Sync + 'static) -> Response {
    let size = file.size;
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).and_then(|h| parse_range(h, size));
    let (start, end, status) = match range {
        Some((a, b)) => (a, b, StatusCode::PARTIAL_CONTENT),
        None => (0, size.saturating_sub(1), StatusCode::OK),
    };
    let touch = Arc::new(touch);
    let f2 = file.clone();
    let stream = futures_util::stream::unfold((start, None::<tokio::fs::File>), move |(pos, handle)| {
        let (state, file, touch) = (state.clone(), f2.clone(), touch.clone());
        async move {
            if pos > end {
                return None;
            }
            let len = CHUNK.min(end + 1 - pos);
            let deadline = Instant::now() + Duration::from_secs(120);
            let waited = Instant::now();
            loop {
                match file.have(&state, pos, pos + len).await {
                    Ok(true) => {
                        if waited.elapsed() > Duration::from_secs(3) {
                            tracing::info!("torrent {}: waited {:.0} s for bytes {pos}.. of {}", &file.hash[..8], waited.elapsed().as_secs_f64(), file.size);
                        }
                        break;
                    }
                    Ok(false) if Instant::now() < deadline => {
                        touch();
                        tokio::time::sleep(Duration::from_millis(400)).await;
                    }
                    Ok(false) => return Some((Err(std::io::Error::other("the torrent stopped coming in")), (end + 1, None))),
                    Err(e) => return Some((Err(std::io::Error::other(e.to_string())), (end + 1, None))),
                }
            }
            let mut fh = match handle {
                Some(h) => h,
                None => match tokio::fs::File::open(&file.path).await {
                    Ok(h) => h,
                    Err(e) => return Some((Err(e), (end + 1, None))),
                },
            };
            let mut buf = vec![0u8; len as usize];
            let res = async {
                fh.seek(SeekFrom::Start(pos)).await?;
                fh.read_exact(&mut buf).await?;
                Ok::<_, std::io::Error>(())
            }
            .await;
            touch();
            match res {
                Ok(()) => Some((Ok(axum::body::Bytes::from(buf)), (pos + len, Some(fh)))),
                Err(e) => Some((Err(e), (end + 1, None))),
            }
        }
    });
    let mut r = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type(&file.name))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, end + 1 - start);
    if status == StatusCode::PARTIAL_CONTENT {
        r = r.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"));
    }
    r.body(Body::from_stream(stream)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::parse_range;

    #[test]
    fn torrent_info_hash() {
        // d4:infod4:name1:ae4:spami1ee  -> sha1("d4:name1:ae")
        let t = b"d8:announce3:url4:infod4:name1:ae4:spami1ee";
        let want = { use sha1::Digest; hex::encode(sha1::Sha1::digest(b"d4:name1:ae")) };
        assert_eq!(super::info_hash(t), Some(want));
        assert_eq!(super::info_hash(b"not a torrent"), None);
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=0-5000", 1000), Some((0, 999)));
        assert_eq!(parse_range("bytes=1000-", 1000), None);
    }
}
