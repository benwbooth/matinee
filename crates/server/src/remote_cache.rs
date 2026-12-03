//! A debrid file served to players through a read-ahead block cache.
//!
//! Premiumize's CDN takes 0.4–3 s to start answering a request at a new spot
//! in the file. After a seek AVPlayer (iOS) reads in 64 KB pieces, one after
//! another, so passing each through cost seconds per piece and a seek took
//! minutes to fill. Here the file is read in 1 MB blocks, several at once in
//! one upstream request, and kept a little ahead of where the player reads:
//! its small reads come out of memory.

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use futures_util::StreamExt;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

const BLOCK: u64 = 1 << 20;
/// Blocks fetched in one upstream request (and kept ahead of the reader).
const RUN: u64 = 8;
/// Blocks kept per file (oldest go first).
const KEEP: usize = 96;
/// Files kept at once.
const FILES: usize = 3;

struct Inner {
    blocks: HashMap<u64, Bytes>,
    order: VecDeque<u64>,
    inflight: HashSet<u64>,
    /// Blocks whose fetch failed (cleared when retried).
    failed: HashSet<u64>,
}

pub struct RemoteFile {
    url: String,
    http: reqwest::Client,
    pub size: u64,
    inner: Mutex<Inner>,
    notify: tokio::sync::Notify,
}

static FILES_OPEN: LazyLock<Mutex<VecDeque<Arc<RemoteFile>>>> = LazyLock::new(Default::default);

/// The cached file for `url` (its size asked of the CDN the first time).
pub async fn open(url: &str, http: &reqwest::Client) -> anyhow::Result<Arc<RemoteFile>> {
    if let Some(f) = FILES_OPEN.lock().unwrap().iter().find(|f| f.url == url) {
        return Ok(f.clone());
    }
    // One block's worth: the size from Content-Range, and the first block kept.
    let res = http.get(url).header(header::RANGE, format!("bytes=0-{}", BLOCK - 1)).send().await?.error_for_status()?;
    let size = match res.headers().get(header::CONTENT_RANGE).and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit('/').next()).and_then(|v| v.parse::<u64>().ok()) {
        Some(n) => n,
        None if res.status() == StatusCode::OK => res.content_length().ok_or_else(|| anyhow::anyhow!("the CDN gave no size"))?,
        None => anyhow::bail!("the CDN gave no size"),
    };
    let ranged = res.status() == StatusCode::PARTIAL_CONTENT;
    let first = if ranged { Some(res.bytes().await?) } else { None };
    let f = Arc::new(RemoteFile {
        url: url.to_owned(),
        http: http.clone(),
        size,
        inner: Mutex::new(Inner { blocks: HashMap::new(), order: VecDeque::new(), inflight: HashSet::new(), failed: HashSet::new() }),
        notify: tokio::sync::Notify::new(),
    });
    if let Some(b) = first {
        f.store(0, b);
    }
    let mut open = FILES_OPEN.lock().unwrap();
    if let Some(other) = open.iter().find(|o| o.url == url) {
        return Ok(other.clone());
    }
    open.push_back(f.clone());
    while open.len() > FILES {
        open.pop_front();
    }
    Ok(f)
}

impl RemoteFile {
    fn blocks(&self) -> u64 {
        self.size.div_ceil(BLOCK)
    }

    fn store(&self, n: u64, b: Bytes) {
        let mut i = self.inner.lock().unwrap();
        i.inflight.remove(&n);
        if i.blocks.insert(n, b).is_none() {
            i.order.push_back(n);
        }
        while i.order.len() > KEEP {
            if let Some(old) = i.order.pop_front() {
                i.blocks.remove(&old);
            }
        }
        drop(i);
        self.notify.notify_waiters();
    }

    /// Starts fetching blocks from `n` on (up to RUN of them, stopping at one
    /// already here or on its way) in one upstream request.
    fn fetch_from(self: &Arc<Self>, n: u64) {
        self.fetch_run(n, RUN);
    }

    /// The same, up to `run` blocks.
    fn fetch_run(self: &Arc<Self>, n: u64, run: u64) {
        let last = self.blocks();
        let (from, to) = {
            let mut i = self.inner.lock().unwrap();
            let mut k = n;
            while k < last && k < n + run && !i.blocks.contains_key(&k) && !i.inflight.contains(&k) {
                i.inflight.insert(k);
                i.failed.remove(&k);
                k += 1;
            }
            (n, k)
        };
        if from == to {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            let (a, b) = (from * BLOCK, (to * BLOCK).min(me.size) - 1);
            let res = async {
                let r = me.http.get(&me.url).header(header::RANGE, format!("bytes={a}-{b}")).send().await?.error_for_status()?;
                if r.status() != StatusCode::PARTIAL_CONTENT && a > 0 {
                    anyhow::bail!("the CDN ignored the byte range");
                }
                let mut body = r.bytes_stream();
                let (mut k, mut buf) = (from, Vec::with_capacity(BLOCK as usize));
                while let Some(chunk) = tokio::time::timeout(Duration::from_secs(30), body.next()).await.map_err(|_| anyhow::anyhow!("the CDN stalled"))? {
                    let mut chunk = &chunk?[..];
                    while !chunk.is_empty() && k < to {
                        let want = (BLOCK.min(me.size - k * BLOCK) as usize) - buf.len();
                        let take = want.min(chunk.len());
                        buf.extend_from_slice(&chunk[..take]);
                        chunk = &chunk[take..];
                        if buf.len() as u64 == BLOCK.min(me.size - k * BLOCK) {
                            me.store(k, Bytes::from(std::mem::replace(&mut buf, Vec::with_capacity(BLOCK as usize))));
                            k += 1;
                        }
                    }
                }
                Ok(())
            }
            .await;
            // Whatever didn't arrive is no longer on its way.
            let mut i = me.inner.lock().unwrap();
            for k in from..to {
                if i.inflight.remove(&k) {
                    i.failed.insert(k);
                }
            }
            drop(i);
            if let Err(e) = res {
                tracing::warn!("debrid read-ahead at block {from}: {e:#}");
            }
            me.notify.notify_waiters();
        });
    }

    /// Block `n`, fetched if need be; the next few start coming too.
    async fn block(self: &Arc<Self>, n: u64) -> std::io::Result<Bytes> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
        let mut retried = false;
        loop {
            let notified = self.notify.notified();
            {
                let i = self.inner.lock().unwrap();
                if let Some(b) = i.blocks.get(&n) {
                    let b = b.clone();
                    drop(i);
                    // Keep RUN blocks ahead of the reader.
                    for k in n + 1..n + 1 + RUN {
                        if k < self.blocks() && !self.has(k) {
                            self.fetch_from(k);
                            break;
                        }
                    }
                    return Ok(b);
                }
                let failed = i.failed.contains(&n);
                let coming = i.inflight.contains(&n);
                drop(i);
                if failed && retried {
                    return Err(std::io::Error::other("couldn't read the file from Premiumize"));
                }
                if !coming {
                    retried |= failed;
                    // A cold spot (a seek): the block wanted comes on its
                    // own, so it isn't waiting behind seven more; the next
                    // ones come alongside in a second request.
                    self.fetch_run(n, 1);
                    if n + 1 < self.blocks() && !self.has(n + 1) {
                        self.fetch_from(n + 1);
                    }
                }
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return Err(std::io::Error::other("Premiumize took too long"));
            }
        }
    }

    fn has(&self, n: u64) -> bool {
        let i = self.inner.lock().unwrap();
        i.blocks.contains_key(&n) || i.inflight.contains(&n)
    }

    /// The bytes the request's Range asks for (all of them without one).
    pub fn serve(self: Arc<Self>, headers: &HeaderMap, content_type: &str, touch: impl Fn() + Send + Sync + 'static) -> Response {
        let size = self.size;
        let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).and_then(|h| crate::torrent_stream::parse_range(h, size));
        let (start, end, status) = match range {
            Some((a, b)) => (a, b, StatusCode::PARTIAL_CONTENT),
            None => (0, size.saturating_sub(1), StatusCode::OK),
        };
        let touch = Arc::new(touch);
        let stream = futures_util::stream::unfold(start, move |pos| {
            let (me, touch) = (self.clone(), touch.clone());
            async move {
                if pos > end || size == 0 {
                    return None;
                }
                let n = pos / BLOCK;
                let res = me.block(n).await;
                touch();
                match res {
                    Ok(b) => {
                        let off = (pos - n * BLOCK) as usize;
                        let stop = ((end + 1 - n * BLOCK) as usize).min(b.len());
                        if off >= stop {
                            return Some((Err(std::io::Error::other("short block from Premiumize")), end + 1));
                        }
                        Some((Ok(b.slice(off..stop)), n * BLOCK + stop as u64))
                    }
                    Err(e) => Some((Err(e), end + 1)),
                }
            }
        });
        let mut r = Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, content_type)
            .header(header::ACCEPT_RANGES, "bytes")
            .header(header::CONTENT_LENGTH, end + 1 - start);
        if status == StatusCode::PARTIAL_CONTENT {
            r = r.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"));
        }
        r.body(Body::from_stream(stream)).unwrap_or_default()
    }
}
