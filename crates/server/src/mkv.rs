//! The keyframes of a Matroska file's video, from its index (Cues): where an
//! HLS stream of the file can be cut without re-encoding, known up front, so
//! the playlist can list the whole film (a VOD playlist, seekable anywhere)
//! instead of growing as ffmpeg goes. Reads a few kilobytes, never the clusters.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const SEEK: u32 = 0x4DBB;
const SEEK_ID: u32 = 0x53AB;
const SEEK_POSITION: u32 = 0x53AC;
const INFO: u32 = 0x1549_A966;
const TIMECODE_SCALE: u32 = 0x2A_D7B1;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_NUMBER: u32 = 0xD7;
const TRACK_TYPE: u32 = 0x83;
const CUES: u32 = 0x1C53_BB6B;
const CUE_POINT: u32 = 0xBB;
const CUE_TIME: u32 = 0xB3;
const CUE_TRACK_POSITIONS: u32 = 0xB7;
const CUE_TRACK: u32 = 0xF7;
const CLUSTER: u32 = 0x1F43_B675;

/// An element size meaning "unknown" (live-written files).
const UNKNOWN: u64 = u64::MAX;

fn read_id<R: Read>(r: &mut R) -> Option<u32> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b).ok()?;
    let len = b[0].leading_zeros() as usize + 1;
    if len > 4 {
        return None;
    }
    let mut id = b[0] as u32;
    for _ in 1..len {
        r.read_exact(&mut b).ok()?;
        id = (id << 8) | b[0] as u32;
    }
    Some(id)
}

fn read_size<R: Read>(r: &mut R) -> Option<u64> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b).ok()?;
    let len = b[0].leading_zeros() as usize + 1;
    if len > 8 {
        return None;
    }
    let mut v = (b[0] as u64) & (0xFF >> len);
    let mut all_ones = v == (0xFF >> len) as u64;
    for _ in 1..len {
        r.read_exact(&mut b).ok()?;
        v = (v << 8) | b[0] as u64;
        all_ones &= b[0] == 0xFF;
    }
    Some(if all_ones { UNKNOWN } else { v })
}

fn uint(data: &[u8]) -> u64 {
    data.iter().fold(0u64, |acc, b| (acc << 8) | *b as u64)
}

/// The children of an element's body: (id, body).
fn children(data: &[u8]) -> Vec<(u32, &[u8])> {
    let mut out = Vec::new();
    let mut c = std::io::Cursor::new(data);
    while (c.position() as usize) < data.len() {
        let (Some(id), Some(size)) = (read_id(&mut c), read_size(&mut c)) else { break };
        let start = c.position() as usize;
        let end = if size == UNKNOWN { data.len() } else { (start + size as usize).min(data.len()) };
        out.push((id, &data[start..end]));
        c.set_position(end as u64);
    }
    out
}

/// An element's whole body at `pos` (absolute), if it's `want` and not huge.
fn body_at<R: Read + Seek>(r: &mut R, pos: u64, want: u32, limit: u64) -> Option<Vec<u8>> {
    r.seek(SeekFrom::Start(pos)).ok()?;
    if read_id(r)? != want {
        return None;
    }
    let size = read_size(r)?;
    if size == UNKNOWN || size > limit {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    r.read_exact(&mut buf).ok()?;
    Some(buf)
}

/// The video's keyframe times in seconds, sorted, from the file's Cues.
/// `None` when it isn't Matroska or has no usable index.
pub fn keyframes(path: &Path) -> Option<Vec<f64>> {
    keyframes_in(&mut BufReader::new(File::open(path).ok()?))
}

/// The same from anything seekable: a file, or an HTTP file read in byte
/// ranges (`RangeReader`, for debrid streams).
pub fn keyframes_in<R: Read + Seek>(r: &mut R) -> Option<Vec<f64>> {
    let mut r = r;
    // EBML header, then the Segment.
    let _ = read_id(&mut r)?;
    let head = read_size(&mut r)?;
    r.seek(SeekFrom::Current(head as i64)).ok()?;
    if read_id(&mut r)? != SEGMENT {
        return None;
    }
    let _ = read_size(&mut r)?;
    let seg = r.stream_position().ok()?;

    // Top-level elements up to the first Cluster; the SeekHead says where
    // the rest are (Cues usually sit after the clusters).
    let (mut info, mut tracks, mut cues_pos) = (None, None, None);
    let mut pos = seg;
    for _ in 0..64 {
        r.seek(SeekFrom::Start(pos)).ok()?;
        let Some(id) = read_id(&mut r) else { break };
        let Some(size) = read_size(&mut r) else { break };
        let body = r.stream_position().ok()?;
        match id {
            CLUSTER => break,
            SEEK_HEAD | INFO | TRACKS if size != UNKNOWN && size < 4 << 20 => {
                let mut buf = vec![0u8; size as usize];
                r.read_exact(&mut buf).ok()?;
                match id {
                    SEEK_HEAD => {
                        for (sid, s) in children(&buf) {
                            if sid != SEEK {
                                continue;
                            }
                            let kids = children(s);
                            let target = kids.iter().find(|(k, _)| *k == SEEK_ID).map(|(_, v)| uint(v) as u32);
                            let at = kids.iter().find(|(k, _)| *k == SEEK_POSITION).map(|(_, v)| uint(v));
                            match (target, at) {
                                (Some(CUES), Some(at)) => cues_pos = Some(seg + at),
                                (Some(INFO), Some(at)) if info.is_none() => info = body_at(&mut r, seg + at, INFO, 1 << 20),
                                (Some(TRACKS), Some(at)) if tracks.is_none() => tracks = body_at(&mut r, seg + at, TRACKS, 4 << 20),
                                _ => {}
                            }
                        }
                    }
                    INFO => info = Some(buf),
                    _ => tracks = Some(buf),
                }
            }
            CUES => cues_pos = Some(pos),
            _ => {}
        }
        if size == UNKNOWN {
            break;
        }
        pos = body + size;
    }

    let scale = info
        .as_deref()
        .and_then(|i| children(i).into_iter().find(|(k, _)| *k == TIMECODE_SCALE).map(|(_, v)| uint(v)))
        .unwrap_or(1_000_000) as f64
        / 1e9;
    let video = children(tracks.as_deref()?).into_iter().filter(|(k, _)| *k == TRACK_ENTRY).find_map(|(_, t)| {
        let kids = children(t);
        let kind = kids.iter().find(|(k, _)| *k == TRACK_TYPE).map(|(_, v)| uint(v));
        let num = kids.iter().find(|(k, _)| *k == TRACK_NUMBER).map(|(_, v)| uint(v));
        (kind == Some(1)).then_some(num).flatten()
    })?;
    let cues = body_at(&mut r, cues_pos?, CUES, 64 << 20)?;
    let mut times: Vec<f64> = children(&cues)
        .into_iter()
        .filter(|(k, _)| *k == CUE_POINT)
        .filter_map(|(_, p)| {
            let kids = children(p);
            let t = kids.iter().find(|(k, _)| *k == CUE_TIME).map(|(_, v)| uint(v))?;
            let for_video = kids.iter().filter(|(k, _)| *k == CUE_TRACK_POSITIONS).any(|(_, tp)| children(tp).iter().any(|(k, v)| *k == CUE_TRACK && uint(v) == video));
            for_video.then_some(t as f64 * scale)
        })
        .collect();
    times.sort_by(|a, b| a.total_cmp(b));
    times.dedup_by(|a, b| (*a - *b).abs() < 0.001);
    // An index with only a handful of points (one per few minutes) can't
    // place segments well: treat it as none.
    (times.len() >= 2).then_some(times)
}

/// An HTTP file read with Range requests, a block at a time (kept), for
/// reading a remote Matroska file's header and Cues without downloading it.
/// Blocking: call from `spawn_blocking` inside the Tokio runtime.
pub struct RangeReader {
    url: String,
    http: reqwest::Client,
    rt: tokio::runtime::Handle,
    pos: u64,
    blocks: std::collections::HashMap<u64, Vec<u8>>,
    /// Requests made; a limit keeps a file without Cues from being read whole.
    requests: usize,
}

const BLOCK: u64 = 1 << 20;

impl RangeReader {
    pub fn new(url: &str, http: reqwest::Client, rt: tokio::runtime::Handle) -> Self {
        Self { url: url.to_owned(), http, rt, pos: 0, blocks: Default::default(), requests: 0 }
    }

    fn block(&mut self, n: u64) -> std::io::Result<&Vec<u8>> {
        if !self.blocks.contains_key(&n) {
            if self.requests >= 24 {
                return Err(std::io::Error::other("too many range requests"));
            }
            self.requests += 1;
            let (from, to) = (n * BLOCK, n * BLOCK + BLOCK - 1);
            let req = self.http.get(&self.url).header(reqwest::header::RANGE, format!("bytes={from}-{to}"));
            let bytes = self
                .rt
                .block_on(async move {
                    let r = req.send().await?.error_for_status()?;
                    if r.status() != reqwest::StatusCode::PARTIAL_CONTENT && from > 0 {
                        // A server ignoring Range would send the whole file.
                        return Ok(Vec::new());
                    }
                    Ok::<_, reqwest::Error>(r.bytes().await?.to_vec())
                })
                .map_err(std::io::Error::other)?;
            let mut v = bytes;
            v.truncate(BLOCK as usize);
            self.blocks.insert(n, v);
        }
        Ok(&self.blocks[&n])
    }
}

impl Read for RangeReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let (n, off) = (self.pos / BLOCK, (self.pos % BLOCK) as usize);
        let block = self.block(n)?;
        if off >= block.len() {
            return Ok(0);
        }
        let len = buf.len().min(block.len() - off);
        buf[..len].copy_from_slice(&block[off..off + len]);
        self.pos += len as u64;
        Ok(len)
    }
}

impl Seek for RangeReader {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.pos = match to {
            SeekFrom::Start(p) => p,
            SeekFrom::Current(d) => self.pos.checked_add_signed(d).ok_or_else(|| std::io::Error::other("seek before start"))?,
            SeekFrom::End(_) => return Err(std::io::Error::other("no seeking from the end")),
        };
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vints() {
        assert_eq!(read_id(&mut &[0x1A, 0x45, 0xDF, 0xA3][..]), Some(0x1A45_DFA3));
        assert_eq!(read_size(&mut &[0x81][..]), Some(1));
        assert_eq!(read_size(&mut &[0x40, 0x02][..]), Some(2));
        assert_eq!(read_size(&mut &[0xFF][..]), Some(UNKNOWN));
    }

    #[test]
    fn not_matroska() {
        let dir = std::env::temp_dir().join(format!("mkv-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("x.mp4");
        std::fs::write(&f, b"\0\0\0\x18ftypmp42").unwrap();
        assert!(keyframes(&f).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod real_file {
    /// MKV_TEST_FILE=/path/to.mkv cargo test -p matinee-server mkv::real_file -- --nocapture
    #[test]
    fn prints_keyframes() {
        let Ok(p) = std::env::var("MKV_TEST_FILE") else { return };
        let t0 = std::time::Instant::now();
        let k = super::keyframes(std::path::Path::new(&p)).expect("keyframes");
        println!("{} keyframes in {:?}; first {:?}; last {:?}", k.len(), t0.elapsed(), &k[..k.len().min(12)], k.last());
    }
}

#[cfg(test)]
mod range_tests {
    /// MATINEE_TEST_MKV_URL=<an .mkv over HTTP> cargo test -p matinee-server range_keyframes -- --ignored
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn range_keyframes() {
        let url = std::env::var("MATINEE_TEST_MKV_URL").expect("MATINEE_TEST_MKV_URL");
        let rt = tokio::runtime::Handle::current();
        let t0 = std::time::Instant::now();
        let (times, requests) = tokio::task::spawn_blocking(move || {
            let mut r = super::RangeReader::new(&url, reqwest::Client::new(), rt);
            (super::keyframes_in(&mut r), r.requests)
        })
        .await
        .unwrap();
        let times = times.expect("keyframes");
        println!("{} keyframes, last {:.1}s, {requests} requests, {:?}", times.len(), times.last().unwrap(), t0.elapsed());
        assert!(times.len() > 100);
    }
}
