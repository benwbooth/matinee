//! Playback: probe the file, decide direct play / remux / transcode for what
//! the client can decode, run ffmpeg into an HLS session when needed (Vulkan
//! on the GPU: decode, scale and HDR tone mapping with libplacebo, H.264
//! encode; VAAPI and software as fallbacks), serve subtitles as WebVTT, and
//! record progress.

use crate::AppState;
use crate::auth::User;
use crate::error::{AppError, AppResult, bad};
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::Utc;
use matinee_core::*;
use serde_json::{json, Value};
use sqlx::Row;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

fn ffmpeg() -> String {
    std::env::var("MATINEE_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}
fn ffprobe() -> String {
    std::env::var("MATINEE_FFPROBE").unwrap_or_else(|_| "ffprobe".into())
}

#[derive(Debug, Clone)]
pub struct Probe {
    pub duration: f64,
    pub format: String,
    pub bitrate: u64,
    pub video_codec: String,
    pub video_tag: String,
    pub pix_fmt: String,
    pub width: u32,
    pub height: u32,
    pub hdr: bool,
    /// Dolby Vision with no HDR10/SDR picture underneath (profile 5,
    /// compatibility id 0): shown as it is, it comes out purple and green.
    /// Only libplacebo's Dolby Vision reshaping gets the colours right, so
    /// it's always converted (the GPU chain).
    pub dovi_only: bool,
    pub audio: Vec<(usize, Value)>,
    pub subs: Vec<(usize, Value)>,
}

pub fn sv(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}
pub fn tag(v: &Value, k: &str) -> String {
    v.get("tags").and_then(|t| t.get(k)).and_then(Value::as_str).unwrap_or_default().to_owned()
}
pub fn disposition(v: &Value, k: &str) -> bool {
    v.get("disposition").and_then(|d| d.get(k)).and_then(Value::as_i64).unwrap_or(0) == 1
}

pub fn parse_probe(v: &Value) -> Probe {
    let streams: Vec<Value> = v.get("streams").and_then(Value::as_array).cloned().unwrap_or_default();
    let video = streams.iter().find(|s| sv(s, "codec_type") == "video" && !disposition(s, "attached_pic")).cloned().unwrap_or(Value::Null);
    let audio: Vec<(usize, Value)> = streams.iter().filter(|s| sv(s, "codec_type") == "audio").cloned().enumerate().collect();
    let subs: Vec<(usize, Value)> = streams.iter().filter(|s| sv(s, "codec_type") == "subtitle").cloned().enumerate().collect();
    let format = v.get("format").cloned().unwrap_or(Value::Null);
    let transfer = sv(&video, "color_transfer");
    Probe {
        duration: sv(&format, "duration").parse().unwrap_or(0.0),
        format: sv(&format, "format_name"),
        bitrate: sv(&format, "bit_rate").parse().unwrap_or(0),
        video_codec: sv(&video, "codec_name"),
        video_tag: sv(&video, "codec_tag_string"),
        pix_fmt: sv(&video, "pix_fmt"),
        width: video.get("width").and_then(Value::as_u64).unwrap_or(0) as u32,
        height: video.get("height").and_then(Value::as_u64).unwrap_or(0) as u32,
        hdr: transfer == "smpte2084" || transfer == "arib-std-b67",
        dovi_only: video.get("side_data_list").and_then(Value::as_array).is_some_and(|l| {
            l.iter().any(|d| sv(d, "side_data_type") == "DOVI configuration record" && d.get("dv_bl_signal_compatibility_id").and_then(Value::as_i64) == Some(0))
        }),
        audio,
        subs,
    }
}

pub async fn probe(state: &AppState, file_id: i64, path: &str) -> AppResult<Probe> {
    let cached: Option<String> = sqlx::query_scalar("SELECT probe FROM media_files WHERE id = ?").bind(file_id).fetch_one(&state.db).await?;
    if let Some(json) = cached.and_then(|c| serde_json::from_str::<Value>(&c).ok()) {
        return Ok(parse_probe(&json));
    }
    let out = tokio::process::Command::new(ffprobe())
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", path])
        .output()
        .await
        .map_err(|e| anyhow::anyhow!("can't run ffprobe: {e}"))?;
    if !out.status.success() {
        return Err(bad(format!("Can't read the video: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    let json: Value = serde_json::from_slice(&out.stdout).map_err(anyhow::Error::from)?;
    let p = parse_probe(&json);
    sqlx::query("UPDATE media_files SET probe = ?, duration_secs = ? WHERE id = ?").bind(json.to_string()).bind(p.duration).bind(file_id).execute(&state.db).await?;
    Ok(p)
}

pub fn video_ok(c: &ClientCaps, p: &Probe) -> Option<String> {
    let ten_bit = p.pix_fmt.contains("10") || p.pix_fmt.contains("12");
    // Hardware decoders on phones/browsers (VideoToolbox, MSE) only decode
    // 4:2:0 (and 8/10-bit); 4:2:2, 4:4:4 or 12-bit play as a black screen with
    // audio. Desktop mpv (c.mkv) handles them in software.
    let bad_chroma = !c.mkv && (p.pix_fmt.contains("422") || p.pix_fmt.contains("444") || p.pix_fmt.contains("12"));
    let codec_ok = !bad_chroma && match p.video_codec.as_str() {
        "h264" => c.h264 && !ten_bit,
        "hevc" => c.hevc,
        "av1" => c.av1,
        "vp9" => c.vp9,
        _ => false,
    };
    if !codec_ok {
        let extra = if bad_chroma { format!(" ({})", p.pix_fmt) } else if ten_bit { " 10-bit".into() } else { String::new() };
        return Some(format!("this device can't decode {}{extra}", p.video_codec.to_uppercase()));
    }
    if p.dovi_only {
        return Some("it's Dolby Vision with no HDR10 picture underneath (profile 5); converting its colours".into());
    }
    if p.hdr && !c.hdr {
        return Some("it's HDR and this screen isn't; tone mapping".into());
    }
    if c.max_height > 0 && p.height > c.max_height + 64 {
        return Some(format!("{}p is more than this screen needs", p.height));
    }
    if c.max_bitrate > 0 && p.bitrate > c.max_bitrate {
        return Some("the file's bitrate is more than the connection allows".into());
    }
    None
}

pub fn audio_ok(c: &ClientCaps, codec: &str, channels: u32) -> bool {
    let codec_ok = match codec {
        "aac" | "mp3" => true,
        "ac3" => c.ac3,
        "eac3" => c.eac3,
        "opus" | "vorbis" => c.opus,
        "flac" => c.flac,
        _ => false,
    };
    codec_ok && channels <= 8
}

pub fn container_ok(c: &ClientCaps, format: &str) -> bool {
    format.contains("mp4") || format.contains("mov") || (format.contains("matroska") && c.mkv) || (format.contains("webm") && (c.vp9 || c.av1))
}

pub fn is_image_sub(codec: &str) -> bool {
    matches!(codec, "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub")
}

pub struct Session {
    pub id: String,
    pub user: i64,
    pub dir: PathBuf,
    child: Mutex<Option<tokio::process::Child>>,
    last_access: Mutex<Instant>,
    /// A debrid link being streamed (instead of a file on the drive).
    pub remote: Option<String>,
    pub title_id: Option<i64>,
    pub episode_id: Option<i64>,
    /// A torrent being streamed while qBittorrent downloads it.
    pub torrent: Option<Arc<crate::torrent_stream::TorrentFile>>,
    /// Secret for ffmpeg's own reads of the torrent (it can't sign in).
    pub feed: Option<String>,
    /// Played privately: its progress isn't recorded.
    pub private: bool,
    /// A whole-film HLS playlist (ffmpeg restarted where the player asks).
    pub vod: Option<Vod>,
    /// A debrid (or torrent) stream: its folder is in memory, played pieces
    /// are deleted as they go, and ffmpeg waits when it gets far ahead.
    pub ram: bool,
    /// The last segment the player asked for (RAM sessions).
    played: std::sync::atomic::AtomicUsize,
    /// ffmpeg is stopped (SIGSTOP) for being far enough ahead.
    paused: std::sync::atomic::AtomicBool,
    /// Its subtitles' folder (in memory, named by a random id), shared by the
    /// sessions of the same link; gone with the last of them.
    pub subs_dir: Option<PathBuf>,
}

/// Where a session's pieces go: debrid (and torrent) streams in memory
/// only, named by the session's random id; files on the drive on the disk.
fn session_dir(state: &AppState, id: &str, remote: bool) -> PathBuf {
    if remote { state.config.ram_dir.join(id) } else { state.config.data_dir.join("transcode").join(id) }
}

/// Pieces kept behind the one playing (a short step back needs no restart).
const RAM_BEHIND: usize = 3;
/// How far ahead ffmpeg may get before it waits, and where it goes on.
const RAM_AHEAD_STOP: usize = 30;
const RAM_AHEAD_GO: usize = 15;

impl Session {
    /// A RAM session's segment was asked for: older ones go (memory only
    /// holds what's about to play), and ffmpeg goes on if it was waiting.
    fn ram_played(&self, n: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.played.store(n, Relaxed);
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for e in entries.flatten() {
                let name = e.file_name();
                let name = name.to_string_lossy();
                if let Some(k) = name.strip_prefix("seg").and_then(|x| x.strip_suffix(".m4s")).and_then(|x| x.parse::<usize>().ok())
                    && (k + RAM_BEHIND < n || (self.vod.is_some() && k > n + RAM_AHEAD_STOP * 3))
                {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        self.ram_pace();
    }

    /// Stops ffmpeg (SIGSTOP) when it's far ahead of the player, lets it go
    /// on (SIGCONT) once the player catches up: memory holds a few minutes.
    fn ram_pace(&self) {
        use std::sync::atomic::Ordering::Relaxed;
        let played = self.played.load(Relaxed);
        let newest = std::fs::read_dir(&self.dir)
            .map(|d| d.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_prefix("seg").and_then(|x| x.strip_suffix(".m4s")).and_then(|x| x.parse::<usize>().ok())).max().unwrap_or(0))
            .unwrap_or(0);
        let ahead = newest.saturating_sub(played);
        let pid = self.child.lock().unwrap().as_ref().and_then(|c| c.id());
        let Some(pid) = pid else { return };
        if ahead > RAM_AHEAD_STOP && !self.paused.swap(true, Relaxed) {
            unsafe { libc::kill(pid as i32, libc::SIGSTOP) };
        } else if ahead < RAM_AHEAD_GO && self.paused.swap(false, Relaxed) {
            unsafe { libc::kill(pid as i32, libc::SIGCONT) };
        }
    }
}

/// A VOD session: the segments, known up front (the file's keyframes for a
/// remux, every 4 s for a transcode), and what's needed to start ffmpeg at
/// any one of them. Times stay the video's own (-copyts).
pub struct Vod {
    /// Segment starts, then the end (segments + 1 entries).
    pub bounds: Vec<f64>,
    probe: Probe,
    path: String,
    audio: usize,
    mode: String,
    req: PlayRequest,
    /// The encoder attempt that worked (GPU, VAAPI, CPU), kept for restarts.
    attempt: std::sync::atomic::AtomicUsize,
    /// The segment the running ffmpeg started at.
    from: Mutex<usize>,
    restarting: tokio::sync::Mutex<()>,
    /// Every ffmpeg run so far: (first segment, when it started).
    runs: Mutex<Vec<(usize, std::time::SystemTime)>>,
    /// Each track's timescale (from init.mp4), for fixing segment times.
    scales: std::sync::OnceLock<Vec<u32>>,
    /// Text subtitles, offered in the master playlist (AVKit's own menu).
    pub subs: std::sync::OnceLock<Vec<VodSub>>,
    /// For the master playlist: bits per second and picture size.
    bandwidth: u64,
    size: (u32, u32),
}

/// A text subtitle as an HLS rendition: its name, language and WebVTT.
pub struct VodSub {
    pub name: String,
    pub language: String,
    pub default: bool,
    pub forced: bool,
    pub url: String,
}

/// A VOD transcode's bits per second (as ffmpeg_args picks), for the master playlist.
fn vod_bitrate(p: &Probe, req: &PlayRequest) -> u64 {
    let h = vod_size(p, req).1;
    let b: u64 = if h >= 2000 { 20_000_000 } else if h >= 1000 { 8_000_000 } else if h >= 700 { 4_000_000 } else { 2_000_000 };
    (if req.caps.max_bitrate > 0 { b.min(req.caps.max_bitrate * 9 / 10) } else { b }) + 200_000
}

/// A VOD transcode's picture size (as ffmpeg_args scales it).
fn vod_size(p: &Probe, req: &PlayRequest) -> (u32, u32) {
    let h = if req.caps.max_height > 0 { req.caps.max_height.min(p.height).max(360) } else { p.height.min(2160) };
    let w = if p.height > 0 { ((p.width as u64 * h as u64 / p.height as u64) as u32) & !1 } else { 0 };
    (w, h)
}

/// The CODECS attribute for a master playlist, from an init segment's
/// sample entries ("avc1.640028,mp4a.40.2"; HEVC as hvc1.1.6.L150.90).
/// AVPlayer stalls on a master playlist without it.
fn mp4_codecs(init: &[u8]) -> Option<String> {
    let find = |tag: &[u8]| init.windows(4).position(|w| w == tag);
    let mut out = Vec::new();
    if let Some(i) = find(b"avcC") {
        let b = init.get(i + 4..i + 8)?;
        out.push(format!("avc1.{:02X}{:02X}{:02X}", b[1], b[2], b[3]));
    } else if let Some(i) = find(b"hvcC") {
        let b = init.get(i + 4..i + 17)?;
        let space = ["", "A", "B", "C"][(b[1] >> 6) as usize];
        let tier = if b[1] & 0x20 != 0 { "H" } else { "L" };
        let profile = b[1] & 0x1F;
        let compat = u32::from_be_bytes([b[2], b[3], b[4], b[5]]).reverse_bits();
        let mut cons: Vec<u8> = b[6..12].to_vec();
        while cons.last() == Some(&0) {
            cons.pop();
        }
        let tag = if find(b"hev1").is_some() && find(b"hvc1").is_none() { "hev1" } else { "hvc1" };
        let mut s = format!("{tag}.{space}{profile}.{compat:X}.{tier}{}", b[12]);
        for c in cons {
            s.push_str(&format!(".{c:X}"));
        }
        out.push(s);
    }
    if find(b"mp4a").is_some() {
        out.push("mp4a.40.2".into());
    } else if find(b"ec-3").is_some() {
        out.push("ec-3".into());
    } else if find(b"ac-3").is_some() {
        out.push("ac-3".into());
    }
    (!out.is_empty()).then(|| out.join(","))
}

/// RFC 5646 language tags for HLS (ffmpeg's are ISO 639-2: "eng").
fn bcp47(lang: &str) -> String {
    let l = lang.to_lowercase();
    let two = match l.as_str() {
        "eng" => "en", "spa" => "es", "fre" | "fra" => "fr", "ger" | "deu" => "de", "ita" => "it", "por" => "pt", "jpn" => "ja",
        "kor" => "ko", "chi" | "zho" => "zh", "dut" | "nld" => "nl", "rus" => "ru", "swe" => "sv", "nor" | "nob" => "no", "dan" => "da",
        "fin" => "fi", "pol" => "pl", "tur" => "tr", "ara" => "ar", "heb" => "he", "hin" => "hi", "gre" | "ell" => "el", "cze" | "ces" => "cs",
        "hun" => "hu", "tha" => "th", "vie" => "vi", "ind" => "id", "ukr" => "uk", "rum" | "ron" => "ro",
        _ => "",
    };
    if two.is_empty() { if l.is_empty() || l == "und" { "und".into() } else { l } } else { two.into() }
}

/// The MP4 boxes in `b[start..end]`: (type, box start, box end).
fn mp4_boxes(b: &[u8], start: usize, end: usize) -> Vec<([u8; 4], usize, usize)> {
    let mut out = Vec::new();
    let mut i = start;
    while i + 8 <= end {
        let size = u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let kind = [b[i + 4], b[i + 5], b[i + 6], b[i + 7]];
        let size = if size == 0 { end - i } else { size };
        if size < 8 || i + size > end {
            break;
        }
        out.push((kind, i, i + size));
        i += size;
    }
    out
}

/// The tracks' timescales in an init segment (mdhd, track order).
fn mp4_timescales(init: &[u8]) -> Vec<u32> {
    let mut out = Vec::new();
    for (k, s, e) in mp4_boxes(init, 0, init.len()) {
        if &k != b"moov" {
            continue;
        }
        for (k, s, e) in mp4_boxes(init, s + 8, e) {
            if &k != b"trak" {
                continue;
            }
            for (k, s, e) in mp4_boxes(init, s + 8, e) {
                if &k != b"mdia" {
                    continue;
                }
                for (k, s, _) in mp4_boxes(init, s + 8, e) {
                    if &k == b"mdhd" {
                        let off = s + 12 + if init[s + 8] == 1 { 16 } else { 8 };
                        if off + 4 <= init.len() {
                            out.push(u32::from_be_bytes([init[off], init[off + 1], init[off + 2], init[off + 3]]));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Moves a segment onto the film's clock: ffmpeg starts every run's
/// fragments at 0, so each track's decode time (tfdt) gets `base` seconds
/// added (the time of the segment its run started at).
fn mp4_shift(seg: &mut [u8], base: f64, scales: &[u32]) {
    let len = seg.len();
    for (k, s, e) in mp4_boxes(seg, 0, len) {
        if &k != b"moof" {
            continue;
        }
        for (k, s, e) in mp4_boxes(seg, s + 8, e) {
            if &k != b"traf" {
                continue;
            }
            let kids = mp4_boxes(seg, s + 8, e);
            let track = kids.iter().find(|(k, ..)| k == b"tfhd").map(|(_, s, _)| u32::from_be_bytes([seg[s + 12], seg[s + 13], seg[s + 14], seg[s + 15]]));
            let Some(scale) = track.and_then(|t| scales.get(t.saturating_sub(1) as usize)) else { continue };
            let add = (base * *scale as f64).round() as u64;
            if let Some((_, s, _)) = kids.iter().find(|(k, ..)| k == b"tfdt") {
                let s = *s;
                if seg[s + 8] == 1 {
                    let v = u64::from_be_bytes(seg[s + 12..s + 20].try_into().unwrap()) + add;
                    seg[s + 12..s + 20].copy_from_slice(&v.to_be_bytes());
                } else {
                    let v = u32::from_be_bytes(seg[s + 12..s + 16].try_into().unwrap()) as u64 + add;
                    if let Ok(v) = u32::try_from(v) {
                        seg[s + 12..s + 16].copy_from_slice(&v.to_be_bytes());
                    }
                }
            }
        }
    }
}

/// Seconds per segment of a VOD transcode (keyframes forced on this grid).
const VOD_SEGMENT: f64 = 4.0;

fn seg_name(n: usize) -> String {
    format!("seg{n:05}.m4s")
}

impl Vod {
    /// The playlist: every segment of the film, then the end.
    fn playlist(&self) -> String {
        let durs: Vec<f64> = self.bounds.windows(2).map(|w| (w[1] - w[0]).max(0.001)).collect();
        let target = durs.iter().cloned().fold(1.0f64, f64::max).ceil() as u64;
        let mut s = format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MAP:URI=\"init.mp4\"\n");
        for (i, d) in durs.iter().enumerate() {
            s.push_str(&format!("#EXTINF:{d:.6},\n{}\n", seg_name(i)));
        }
        s.push_str("#EXT-X-ENDLIST\n");
        s
    }

    /// Where ffmpeg seeks to start at segment `n`. A remux copies from the
    /// keyframe at or before the seek, but asked for exactly a keyframe's
    /// time the demuxer lands one earlier: aim mid-way into the segment. A
    /// transcode seeks exactly (it decodes from there).
    fn seek_for(&self, n: usize) -> f64 {
        if self.mode == "remux" { (self.bounds[n] + self.bounds[n + 1]) / 2.0 } else { self.bounds[n] }
    }

    /// A served segment on the film's clock (see `mp4_shift`): its run is
    /// the latest one that started at or before it and before it was written.
    fn fix_segment(&self, dir: &std::path::Path, n: usize, bytes: &mut [u8]) {
        let scales = self.scales.get_or_init(|| std::fs::read(dir.join("init.mp4")).map(|b| mp4_timescales(&b)).unwrap_or_default());
        let written = std::fs::metadata(dir.join(seg_name(n))).and_then(|m| m.modified()).ok();
        let run = self.runs.lock().unwrap().iter().rev().find(|(from, started)| *from <= n && written.is_none_or(|w| *started <= w)).map(|r| r.0);
        if let Some(from) = run {
            mp4_shift(bytes, self.bounds[from], scales);
        }
    }

    /// The master playlist: the video (the whole-film playlist) and every
    /// text subtitle, so AVKit's own subtitle menu offers them.
    fn master(&self, dir: &std::path::Path) -> String {
        let mut s = String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n");
        let subs = self.subs.get().map(Vec::as_slice).unwrap_or(&[]);
        let mut names = std::collections::HashSet::new();
        for (k, sub) in subs.iter().enumerate() {
            let mut name = sub.name.replace('"', "'");
            if !names.insert(name.clone()) {
                name = format!("{name} ({})", k + 1);
                names.insert(name.clone());
            }
            s.push_str(&format!(
                "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"{name}\",LANGUAGE=\"{}\",DEFAULT=NO,AUTOSELECT=NO,FORCED={},URI=\"sub{k}.m3u8\"\n",
                bcp47(&sub.language),
                if sub.forced { "YES" } else { "NO" },
            ));
        }
        let (w, h) = self.size;
        let res = if w > 0 && h > 0 { format!(",RESOLUTION={w}x{h}") } else { String::new() };
        let group = if subs.is_empty() { String::new() } else { ",SUBTITLES=\"subs\"".into() };
        let codecs = std::fs::read(dir.join("init.mp4")).ok().and_then(|b| mp4_codecs(&b)).map(|c| format!(",CODECS=\"{c}\"")).unwrap_or_default();
        s.push_str(&format!("#EXT-X-STREAM-INF:BANDWIDTH={}{codecs}{res}{group}\nindex.m3u8\n", self.bandwidth.max(500_000)));
        s
    }

    /// A subtitle rendition: the whole film's WebVTT as one segment.
    fn sub_playlist(&self, k: usize) -> Option<String> {
        let sub = self.subs.get()?.get(k)?;
        let dur = self.bounds.last().copied().unwrap_or(0.0);
        let sep = if sub.url.contains('?') { '&' } else { '?' };
        Some(format!(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXTINF:{dur:.3},\n{}{sep}hls=true\n#EXT-X-ENDLIST\n",
            dur.ceil() as u64,
            sub.url
        ))
    }

    /// The segment a time falls in.
    fn segment_at(&self, t: f64) -> usize {
        let n = self.bounds.len().saturating_sub(1);
        self.bounds[..n].partition_point(|b| *b <= t + 0.0005).saturating_sub(1)
    }
}

/// The segments for a VOD stream of `path`, if it can have one.
async fn vod_bounds(path: &str, mode: &str, duration: f64) -> Option<Vec<f64>> {
    if duration <= 0.0 {
        return None;
    }
    let mut b: Vec<f64> = match mode {
        "transcode" => (0..(duration / VOD_SEGMENT).ceil() as usize).map(|i| i as f64 * VOD_SEGMENT).collect(),
        "remux" if !path.starts_with("http") => {
            let p = PathBuf::from(path);
            tokio::task::spawn_blocking(move || crate::mkv::keyframes(&p)).await.ok()??
        }
        // A debrid file: its header and Cues in byte ranges, so the phone
        // gets a whole-film playlist it can seek in (not a growing one).
        "remux" => {
            let url = path.to_owned();
            let rt = tokio::runtime::Handle::current();
            let http = STREAM_HTTP.clone();
            let found = tokio::task::spawn_blocking(move || crate::mkv::keyframes_in(&mut crate::mkv::RangeReader::new(&url, http, rt)));
            tokio::time::timeout(std::time::Duration::from_secs(20), found).await.ok()?.ok()??
        }
        _ => return None,
    };
    b.retain(|t| *t < duration - 0.05);
    if b.first().copied() != Some(0.0) && b.first().is_some_and(|f| *f > 0.0) {
        // Video starting a hair late: the first segment still starts at 0.
        b.insert(0, 0.0);
    }
    b.push(duration);
    (b.len() >= 2).then_some(b)
}

/// ffmpeg's arguments for one run of a VOD session, from segment `seg` at `t`.
fn vod_args(a: &mut Vec<String>, seg: usize, t: f64, mode: &str) {
    let out = a.pop().unwrap_or_default();
    a.insert(4, "-copyts".into());
    if mode == "remux" {
        // The copied video starts at the keyframe before the seek; without
        // this the re-encoded audio would start at the seek itself, and each
        // track counted from 0 puts the sound up to a segment early.
        a.insert(4, "-noaccurate_seek".into());
    }
    let set = |a: &mut Vec<String>, k: &str, v: String| {
        if let Some(i) = a.iter().position(|x| x == k) {
            a[i + 1] = v;
        }
    };
    // Every keyframe starts a segment (they're the playlist's boundaries).
    set(a, "-hls_time", "0.1".into());
    if mode == "transcode" {
        // hevc_vulkan refuses a GOP that long ("Could not open encoder": the
        // Dolby Vision to HDR10 conversion never started, 2026-12-04); 1000
        // frames is still far past the forced keyframe every VOD_SEGMENT.
        let gop = if a.iter().any(|x| x == "hevc_vulkan") { "1000" } else { "100000" };
        set(a, "-g", gop.into());
        set(a, "-keyint_min", gop.into());
        // The encoder's clock starts at the seek (copyts or not), which is
        // a segment start: a keyframe every VOD_SEGMENT from there.
        let _ = t;
        a.extend(["-force_key_frames".into(), format!("expr:gte(t,n_forced*{VOD_SEGMENT})"), "-sc_threshold".into(), "0".into()]);
    }
    // No edit list: every run's init.mp4 comes out the same (the player
    // loads it once), whatever the run's first timestamp.
    a.extend(["-hls_segment_options".into(), "use_editlist=0".into()]);
    a.extend(["-start_number".into(), seg.to_string(), out]);
}

impl Session {
    /// Segment `n` is there and made by the running ffmpeg (one left by an
    /// earlier run is on a slightly different clock: never mixed in).
    fn vod_ready(&self, v: &Vod, n: usize) -> bool {
        let Some((from, started)) = v.runs.lock().unwrap().last().copied() else { return false };
        n >= from && std::fs::metadata(self.dir.join(seg_name(n))).and_then(|m| m.modified()).is_ok_and(|w| w >= started)
    }

    /// Makes sure ffmpeg is making segment `n`: when it's behind where the
    /// running ffmpeg started, or well past where it got, start it again there.
    async fn vod_ensure(&self, v: &Vod, n: usize) -> AppResult<()> {
        if self.vod_ready(v, n) {
            return Ok(());
        }
        let alive = |s: &Session| s.child.lock().unwrap().as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
        let from = *v.from.lock().unwrap();
        let near = n >= from && (n == from || (1..=4).any(|k| n >= k && self.vod_ready(v, n - k)));
        if near && alive(self) {
            return Ok(());
        }
        let _g = v.restarting.lock().await;
        if self.vod_ready(v, n) || (*v.from.lock().unwrap() == n && alive(self)) {
            return Ok(());
        }
        if let Some(mut c) = self.child.lock().unwrap().take() {
            let _ = c.start_kill();
        }
        if self.ram {
            // The last run's pieces can't be served on this run's clock, and
            // the pacer would count them as "far ahead" and stop the new
            // ffmpeg before its first piece (a seek back then hung 20 s).
            if let Ok(entries) = std::fs::read_dir(&self.dir) {
                for e in entries.flatten() {
                    let name = e.file_name();
                    if name.to_string_lossy().starts_with("seg") {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
            self.played.store(n, std::sync::atomic::Ordering::Relaxed);
        }
        let first = v.attempt.load(std::sync::atomic::Ordering::Relaxed);
        v.runs.lock().unwrap().push((n, std::time::SystemTime::now()));
        let (child, _, attempt) = start_ffmpeg_with(&v.probe, &v.path, v.seek_for(n), v.audio, &v.mode, &self.dir, &v.req, Some(VodStart { seg: n, fresh: false, first_attempt: first })).await?;
        v.attempt.store(attempt, std::sync::atomic::Ordering::Relaxed);
        *self.child.lock().unwrap() = Some(child);
        self.paused.store(false, std::sync::atomic::Ordering::Relaxed);
        *v.from.lock().unwrap() = n;
        Ok(())
    }
}

impl Session {
    pub fn touch(&self) {
        *self.last_access.lock().unwrap() = Instant::now();
        if let Some(t) = &self.torrent {
            crate::torrent_stream::note_use(&t.hash);
        }
    }
}

#[derive(Clone, Default)]
pub struct Sessions {
    map: Arc<Mutex<HashMap<String, Arc<Session>>>>,
}

impl Sessions {
    /// What's playing now: (title, episode) of every session.
    pub fn playing(&self) -> Vec<(Option<i64>, Option<i64>)> {
        self.map.lock().unwrap().values().map(|s| (s.title_id, s.episode_id)).collect()
    }

    /// The torrents being streamed now (their hashes).
    pub fn torrent_hashes(&self) -> Vec<String> {
        self.map.lock().unwrap().values().filter_map(|s| s.torrent.as_ref().map(|t| t.hash.to_lowercase())).collect()
    }

    pub fn get(&self, id: &str) -> Option<Arc<Session>> {
        self.map.lock().unwrap().get(id).cloned()
    }

    fn by_feed(&self, secret: &str) -> Option<Arc<Session>> {
        self.map.lock().unwrap().values().find(|s| s.feed.as_deref() == Some(secret)).cloned()
    }

    fn insert(&self, s: Arc<Session>) {
        self.map.lock().unwrap().insert(s.id.clone(), s);
    }

    pub fn stop(&self, id: &str) {
        let removed = self.map.lock().unwrap().remove(id);
        if let Some(s) = removed {
            if let Some(mut c) = s.child.lock().unwrap().take() {
                let _ = c.start_kill();
            }
            let _ = std::fs::remove_dir_all(&s.dir);
            // The link's subtitles go with the last session playing it.
            if let Some(d) = &s.subs_dir
                && !self.map.lock().unwrap().values().any(|o| o.subs_dir.as_ref() == Some(d))
            {
                let _ = std::fs::remove_dir_all(d);
                forget_subs_dir(d);
            }
        }
    }

    /// Stop sessions nobody asked anything of for two minutes.
    /// Keeps RAM sessions' ffmpeg paced (it may get ahead between requests).
    pub fn start_pacer(&self) {
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let ram: Vec<Arc<Session>> = me.map.lock().unwrap().values().filter(|s| s.ram).cloned().collect();
                for s in ram {
                    s.ram_pace();
                }
            }
        });
    }

    pub fn start_reaper(&self) {
        self.start_pacer();
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                let idle: Vec<String> = me
                    .map
                    .lock()
                    .unwrap()
                    .values()
                    .filter(|s| s.last_access.lock().unwrap().elapsed() > Duration::from_secs(120))
                    .map(|s| s.id.clone())
                    .collect();
                for id in idle {
                    me.stop(&id);
                }
            }
        });
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/play", post(play))
        .route("/api/play/{session}", delete(stop))
        .route("/api/stream/file/{id}", get(direct))
        .route("/api/stream/file/{id}/sub/{n}", get(subtitle))
        .route("/api/stream/remote/{session}", get(remote_file))
        .route("/api/stream/feed/{secret}", get(feed_file))
        .route("/api/stream/torrent/{hash}/status", get(torrent_status))
        .route("/api/stream/remote/{session}/sub/{n}", get(remote_subtitle))
        .route("/api/hls/{session}/{name}", get(hls_file))
        .route("/api/progress", post(progress))
        .route("/api/files/{id}/info", get(file_info))
}

/// What a file on the drive really is (ffprobe, remembered): picture,
/// codecs, HDR kind, size, bitrate, sound, and the release it came as.
async fn file_info(State(state): State<AppState>, user: User, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    grown_up(&user)?;
    let row = sqlx::query("SELECT path, size, quality FROM media_files WHERE id = ? AND present = 1").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let (path, size, quality): (String, i64, String) = (row.get("path"), row.get("size"), row.get("quality"));
    let p = probe(&state, id, &path).await?;
    let release: Option<String> = sqlx::query_scalar("SELECT release FROM file_downloads WHERE path = ? AND release IS NOT NULL AND release != '' ORDER BY at DESC LIMIT 1").bind(&path).fetch_optional(&state.db).await?;
    let release = release.map(|n| n.rsplit("    -    ").next().unwrap_or(&n).trim().to_owned());
    // Dolby Vision's profile, from the stored probe.
    let raw: Option<String> = sqlx::query_scalar("SELECT probe FROM media_files WHERE id = ?").bind(id).fetch_one(&state.db).await?;
    let dv_profile = raw
        .and_then(|r| serde_json::from_str::<Value>(&r).ok())
        .and_then(|v| v.get("streams").and_then(Value::as_array).cloned())
        .and_then(|st| st.iter().find(|s| sv(s, "codec_type") == "video").cloned())
        .and_then(|v| v.get("side_data_list").and_then(Value::as_array).cloned())
        .and_then(|l| l.iter().find(|d| sv(d, "side_data_type") == "DOVI configuration record").and_then(|d| d.get("dv_profile").and_then(Value::as_i64)));
    let hdr = match (dv_profile, p.hdr, p.dovi_only) {
        (Some(n), _, true) => format!("Dolby Vision (profile {n}, no HDR10)"),
        (Some(n), true, _) => format!("Dolby Vision (profile {n}) + HDR10"),
        (Some(n), false, _) => format!("Dolby Vision (profile {n})"),
        (None, true, _) => "HDR".to_owned(),
        _ => "SDR".to_owned(),
    };
    let bitrate = if p.bitrate > 0 { p.bitrate } else if p.duration > 0.0 { (size as f64 * 8.0 / p.duration) as u64 } else { 0 };
    let audio: Vec<Value> = p.audio.iter().map(|(_, a)| json!({ "codec": sv(a, "codec_name"), "channels": a.get("channels").and_then(Value::as_u64), "language": tag(a, "language"), "title": tag(a, "title") })).collect();
    Ok(Json(json!({
        "width": p.width, "height": p.height, "video_codec": p.video_codec, "pix_fmt": p.pix_fmt, "hdr": hdr,
        "size": size, "bitrate": bitrate, "duration": p.duration, "container": p.format, "audio": audio,
        "quality": quality, "release": release,
    })))
}

/// A file on the drive this person may play (kids: by their family rules).
async fn file_allowed(state: &AppState, user: &User, file_id: i64) -> AppResult<()> {
    if !matches!(user.role, Role::Kid | Role::Guest) {
        return Ok(());
    }
    let r = sqlx::query("SELECT title_id, episode_id FROM media_files WHERE id = ?").bind(file_id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    crate::family::check_play(state, user, r.get("title_id"), r.get("episode_id")).await
}

fn grown_up(user: &User) -> AppResult<()> {
    if matches!(user.role, Role::Kid | Role::Guest) { Err(AppError::Forbidden) } else { Ok(()) }
}

/// The file to play: a file, an episode's file or a movie's.
async fn resolve(state: &AppState, req: &PlayRequest) -> AppResult<(i64, String, Option<i64>, Option<i64>)> {
    let row = if let Some(f) = req.file_id {
        sqlx::query("SELECT id, path, title_id, episode_id FROM media_files WHERE id = ? AND present = 1").bind(f).fetch_optional(&state.db).await?
    } else if let Some(e) = req.episode_id {
        sqlx::query("SELECT id, path, title_id, episode_id FROM media_files WHERE episode_id = ? AND present = 1 ORDER BY size DESC LIMIT 1").bind(e).fetch_optional(&state.db).await?
    } else if let Some(t) = req.title_id {
        sqlx::query("SELECT id, path, title_id, episode_id FROM media_files WHERE title_id = ? AND episode_id IS NULL AND present = 1 ORDER BY size DESC LIMIT 1").bind(t).fetch_optional(&state.db).await?
    } else {
        None
    };
    let row = row.ok_or_else(|| bad("Nothing on the drive to play for that."))?;
    Ok((row.get("id"), row.get("path"), row.get("title_id"), row.get("episode_id")))
}

#[allow(clippy::too_many_arguments)]
pub fn ffmpeg_args(p: &Probe, path: &str, start: f64, audio: usize, mode: &str, out: &std::path::Path, req: &PlayRequest, attempt: usize) -> Vec<String> {
    let mut a: Vec<String> = vec!["-hide_banner".into(), "-loglevel".into(), "error".into(), "-nostdin".into()];
    let height = if req.caps.max_height > 0 { req.caps.max_height.min(p.height).max(360) } else { p.height.min(2160) };
    let vk = mode == "transcode" && attempt == 0 && req.burn_subtitle.is_none();
    // VAAPI can't reshape Dolby Vision; libplacebo (vk) and nothing else does.
    let va = mode == "transcode" && attempt == 1 && req.burn_subtitle.is_none() && !p.hdr && !p.dovi_only && !req.crop;
    if vk {
        a.extend(["-init_hw_device", "vulkan=vk:0", "-filter_hw_device", "vk", "-hwaccel", "vulkan", "-hwaccel_output_format", "vulkan"].map(String::from));
    } else if va {
        a.extend(["-init_hw_device", "vaapi=va:/dev/dri/renderD128", "-hwaccel", "vaapi", "-hwaccel_output_format", "vaapi", "-hwaccel_device", "va"].map(String::from));
    }
    if start > 0.0 {
        a.extend(["-ss".into(), format!("{start:.3}")]);
    }
    if path.starts_with("http") {
        // A torrent feed may wait minutes for pieces; a debrid link shouldn't stall long.
        let wait = if path.contains("/api/stream/feed/") { "300000000" } else { "20000000" };
        a.extend(["-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_on_network_error", "1", "-reconnect_delay_max", "10", "-rw_timeout", wait].map(String::from));
    }
    a.extend(["-i".into(), path.into()]);
    a.extend(["-map".into(), "0:v:0".into(), "-map".into(), format!("0:a:{audio}?")]);
    if mode == "remux" {
        a.extend(["-c:v", "copy"].map(String::from));
        if p.video_codec == "hevc" {
            a.extend(["-tag:v", "hvc1"].map(String::from));
        }
    } else {
        // Dolby Vision profile 5 for a screen that shows HDR (mpv): HDR10 in
        // 10-bit HEVC, so nothing is lost but the encode (SDR H.264 was the
        // only way before: no HDR, and soft). Needs the GPU chain.
        let dv_hdr10 = vk && p.dovi_only && req.caps.hdr && req.caps.hevc;
        // The tier goes by the picture's size, not its height alone: a 2.4:1
        // 4K film is 3840x1600 and was sent at the 1080p rate (8 Mbit/s).
        let out_w = if p.height > 0 { p.width as u64 * height as u64 / p.height as u64 } else { 0 };
        let tier = (height as u64).max(out_w * 9 / 16);
        let bitrate: u64 = match tier {
            t if t >= 2000 => if dv_hdr10 { 40_000_000 } else { 20_000_000 },
            t if t >= 1000 => if dv_hdr10 { 15_000_000 } else { 8_000_000 },
            t if t >= 700 => 4_000_000,
            _ => 2_000_000,
        };
        let bitrate = if req.caps.max_bitrate > 0 { bitrate.min(req.caps.max_bitrate * 9 / 10) } else { bitrate };
        // Tone-map whenever outputting 8-bit SDR (h264_vulkan), even on HDR
        // screens, so 10-bit PQ HDR isn't dumped un-tonemapped into 8-bit nv12.
        let tonemap = if p.hdr || p.dovi_only { ":tonemapping=bt.2390:colorspace=bt709:color_primaries=bt709:color_trc=bt709" } else { "" };
        if dv_hdr10 {
            a.extend([
                "-vf".into(),
                format!("libplacebo=w=-2:h={height}:colorspace=bt2020nc:color_primaries=bt2020:color_trc=smpte2084:format=p010"),
                "-c:v".into(),
                "hevc_vulkan".into(),
                "-tag:v".into(),
                "hvc1".into(),
            ]);
            a.extend(["-color_primaries", "bt2020", "-color_trc", "smpte2084", "-colorspace", "bt2020nc"].map(String::from));
        } else if vk {
            a.extend(["-vf".into(), format!("libplacebo=w=-2:h={height}{tonemap}:format=nv12"), "-c:v".into(), "h264_vulkan".into()]);
        } else if va {
            a.extend(["-vf".into(), format!("scale_vaapi=w=-2:h={height}:format=nv12"), "-c:v".into(), "h264_vaapi".into()]);
        } else {
            // Software: tone map on the CPU, burn in an image subtitle if asked.
            let mut chain = format!("scale=-2:{height}");
            if p.hdr && !req.caps.hdr {
                chain.push_str(",tonemapx=tonemap=bt2390:desat=0:peak=100:t=bt709:m=bt709:p=bt709:format=yuv420p");
            } else {
                chain.push_str(",format=yuv420p");
            }
            match req.burn_subtitle {
                Some(s) => {
                    a.extend(["-filter_complex".into(), format!("[0:v:0][0:s:{s}]overlay,{chain}[v]")]);
                    if let Some(pos) = a.iter().position(|x| x == "0:v:0") {
                        a[pos] = "[v]".into();
                    }
                }
                None => a.extend(["-vf".into(), chain]),
            }
            a.extend(["-c:v", "libx264", "-preset", "veryfast"].map(String::from));
        }
        a.extend(["-b:v".into(), bitrate.to_string(), "-maxrate".into(), (bitrate * 3 / 2).to_string(), "-bufsize".into(), (bitrate * 2).to_string()]);
        a.extend(["-g", "48", "-keyint_min", "48"].map(String::from));
    }
    let codec = p.audio.get(audio).map(|(_, s)| sv(s, "codec_name")).unwrap_or_default();
    if mode == "remux" && matches!(codec.as_str(), "aac" | "mp3") {
        a.extend(["-c:a", "copy"].map(String::from));
    } else {
        a.extend(["-c:a", "aac", "-ac", "2", "-b:a", "192k"].map(String::from));
    }
    a.extend(
        [
            "-f", "hls", "-hls_time", "4", "-hls_list_size", "0", "-hls_playlist_type", "event", "-hls_segment_type", "fmp4",
            "-hls_flags", "independent_segments+temp_file", "-hls_fmp4_init_filename", "init.mp4",
        ]
        .map(String::from),
    );
    a.extend(["-hls_segment_filename".into(), out.join("seg%05d.m4s").to_string_lossy().into_owned(), out.join("index.m3u8").to_string_lossy().into_owned()]);
    a
}

/// Where a VOD session's ffmpeg starts: segment `seg`; `fresh` empties the
/// folder first (a restart keeps the segments already made).
#[derive(Clone, Copy)]
struct VodStart {
    seg: usize,
    fresh: bool,
    first_attempt: usize,
}

/// Start ffmpeg, GPU first, falling back; returns once the playlist exists.
#[allow(clippy::too_many_arguments)]
async fn start_ffmpeg(p: &Probe, path: &str, start: f64, audio: usize, mode: &str, dir: &std::path::Path, req: &PlayRequest) -> AppResult<(tokio::process::Child, String)> {
    start_ffmpeg_with(p, path, start, audio, mode, dir, req, None).await.map(|(c, h, _)| (c, h))
}

/// Start ffmpeg (for a VOD session: at a segment, ready once that segment
/// exists); returns the encoder attempt that worked too.
#[allow(clippy::too_many_arguments)]
async fn start_ffmpeg_with(p: &Probe, path: &str, start: f64, audio: usize, mode: &str, dir: &std::path::Path, req: &PlayRequest, vod: Option<VodStart>) -> AppResult<(tokio::process::Child, String, usize)> {
    let attempts = if mode == "remux" { 1 } else { 3 };
    let mut last_err = String::new();
    for attempt in vod.map(|v| v.first_attempt.min(attempts - 1)).unwrap_or(0)..attempts {
        if vod.is_none_or(|v| v.fresh) {
            let _ = tokio::fs::remove_dir_all(dir).await;
        }
        tokio::fs::create_dir_all(dir).await?;
        let mut args = ffmpeg_args(p, path, start, audio, mode, dir, req, attempt);
        if let Some(v) = vod {
            vod_args(&mut args, v.seg, start, mode);
        }
        let mut child = tokio::process::Command::new(ffmpeg())
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| anyhow::anyhow!("can't run ffmpeg: {e}"))?;
        let playlist = match vod {
            Some(v) => dir.join(seg_name(v.seg)),
            None => dir.join("index.m3u8"),
        };
        // A torrent may still be fetching the opening pieces: give it time, and a
        // slow start there isn't the encoder's fault (no falling back for it).
        let torrent = path.contains("/api/stream/feed/");
        let deadline = Instant::now() + Duration::from_secs(if torrent { 240 } else { 30 });
        loop {
            if tokio::fs::metadata(&playlist).await.is_ok() {
                let how = match (mode, attempt) {
                    ("remux", _) => "remux",
                    (_, 0) => "GPU, Vulkan",
                    (_, 1) => "GPU, VAAPI",
                    _ => "CPU",
                };
                return Ok((child, how.into(), attempt));
            }
            if let Ok(Some(_)) = child.try_wait() {
                let mut err = String::new();
                if let Some(mut e) = child.stderr.take() {
                    use tokio::io::AsyncReadExt;
                    let _ = e.read_to_string(&mut err).await;
                }
                last_err = err.lines().rev().take(3).collect::<Vec<_>>().join(" / ");
                tracing::warn!("ffmpeg attempt {attempt} for {path} failed: {last_err}");
                break;
            }
            if Instant::now() > deadline {
                let _ = child.start_kill();
                if torrent {
                    return Err(bad("The torrent is coming in too slowly to play. Try another release (more seeders), or Download it."));
                }
                last_err = "ffmpeg took too long to start".into();
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }
    Err(bad(format!("Couldn't start the video: {last_err}")))
}

async fn play(State(state): State<AppState>, user: User, Json(req): Json<PlayRequest>) -> AppResult<Json<PlayInfo>> {
    Ok(Json(start(state, user, req).await?))
}

/// Decides how to play something for a device and starts the stream (shared
/// with the Jellyfin API).
pub async fn start(state: AppState, user: User, req: PlayRequest) -> AppResult<PlayInfo> {
    if req.source.is_some() {
        grown_up(&user)?;
    }
    let remote = req.source.is_some();
    let private = req.private && crate::auth::User::may_go_private(user.role);
    let session_id = crate::auth::new_token()[..20].to_owned();
    let feed = crate::auth::new_token();
    let (file_id, path, title_id, episode_id, torrent, in_pack) = match &req.source {
        Some(src) => resolve_remote(&state, &req, src, &feed, user.id, private).await?,
        None => {
            let (f, p, t, e) = resolve(&state, &req).await?;
            (f, p, t, e, None, Vec::new())
        }
    };
    if torrent.is_some() {
        // ffprobe reads the torrent through the feed, which finds it by this session.
        state.sessions.insert(Arc::new(Session {
            id: session_id.clone(),
            user: user.id,
            dir: session_dir(&state, &session_id, remote),
            child: Mutex::new(None),
            last_access: Mutex::new(Instant::now()),
            remote: Some(path.clone()),
            title_id,
            episode_id,
            torrent: torrent.clone(),
            feed: Some(feed.clone()),
            private,
            vod: None,
            ram: remote,
            played: std::sync::atomic::AtomicUsize::new(0),
            paused: std::sync::atomic::AtomicBool::new(false),
            subs_dir: remote.then(|| remote_subs_dir(&state, &path)),
        }));
    }
    crate::family::check_play(&state, &user, title_id, episode_id).await?;
    if user.tracked() && !private && (req.start.is_none() || req.start == Some(0.0)) {
        let device: String = sqlx::query_scalar("SELECT device FROM sessions WHERE id = ?").bind(user.session_id).fetch_optional(&state.db).await?.unwrap_or_default();
        crate::family::record_play(&state, user.id, if episode_id.is_some() { None } else { title_id }, episode_id, &device, 0.0).await;
    }
    let p = match if remote { probe_url(&path, if torrent.is_some() { 240 } else { 45 }).await } else { probe(&state, file_id, &path).await } {
        Ok(p) => p,
        Err(e) => {
            state.sessions.stop(&session_id);
            return Err(e);
        }
    };
    let start = match req.start {
        Some(s) => s.max(0.0),
        None => {
            let pos: Option<i64> = match (episode_id, title_id) {
                (Some(e), _) => sqlx::query_scalar("SELECT position FROM watch_state WHERE user_id = ? AND episode_id = ?").bind(user.id).bind(e).fetch_optional(&state.db).await?,
                (None, Some(t)) => sqlx::query_scalar("SELECT position FROM watch_state WHERE user_id = ? AND title_id = ?").bind(user.id).bind(t).fetch_optional(&state.db).await?,
                _ => None,
            };
            // A rewatch of something watched resumes too (its position is
            // kept with the watched mark); every saved point resumes.
            pos.filter(|p| *p >= RESUME_MIN as i64).map(|p| p as f64).unwrap_or(0.0)
        }
    };
    let default_audio = p.audio.iter().position(|(_, s)| disposition(s, "default")).unwrap_or(0);
    let audio = req.audio.unwrap_or(default_audio).min(p.audio.len().saturating_sub(1));
    let (acodec, achannels) = p.audio.get(audio).map(|(_, s)| (sv(s, "codec_name"), s.get("channels").and_then(Value::as_u64).unwrap_or(2) as u32)).unwrap_or_default();
    let video_reason = video_ok(&req.caps, &p);
    let (mode, reason) = if req.burn_subtitle.is_some() {
        ("transcode", "burning in an image subtitle".to_owned())
    } else if req.crop {
        ("transcode", "cropping black bars".to_owned())
    } else if req.force_transcode {
        ("transcode", "asked for a lower quality".to_owned())
    } else if let Some(r) = video_reason {
        ("transcode", r)
    } else if !container_ok(&req.caps, &p.format) {
        ("remux", format!("this device can't open {} files; repackaging", p.format.split(',').next().unwrap_or("these")))
    } else if !req.caps.mkv && p.video_codec == "hevc" && !matches!(p.video_tag.as_str(), "hvc1" | "dvh1") {
        // Apple AVPlayer won't decode HEVC in MP4 tagged `hev1` (black screen
        // with audio); remux retags it to `hvc1` without re-encoding.
        ("remux", "retagging HEVC as hvc1 for this device".to_owned())
    } else if !audio_ok(&req.caps, &acodec, achannels) {
        ("remux", format!("this device can't play {} audio; converting the sound only", acodec.to_uppercase()))
    } else if audio != default_audio {
        ("remux", "a different audio track was picked".to_owned())
    } else {
        ("direct", "Playing the file as it is".to_owned())
    };
    let mut vod_on = false;
    let (url, hls, how, stream_start) = if mode == "direct" && remote {
        state.sessions.insert(Arc::new(Session {
            id: session_id.clone(),
            user: user.id,
            dir: session_dir(&state, &session_id, remote),
            child: Mutex::new(None),
            last_access: Mutex::new(Instant::now()),
            remote: Some(path.clone()),
            title_id,
            episode_id,
            torrent: torrent.clone(),
            feed: Some(feed.clone()),
            private,
            vod: None,
            ram: remote,
            played: std::sync::atomic::AtomicUsize::new(0),
            paused: std::sync::atomic::AtomicBool::new(false),
            subs_dir: remote.then(|| remote_subs_dir(&state, &path)),
        }));
        // The session's secret rides along: AVPlayer (iOS) leaves the
        // sign-in cookie off some of its byte-range loads, and a 401 there
        // made seeking fail.
        (format!("/api/stream/remote/{session_id}?k={feed}"), false, "direct".to_owned(), 0.0)
    } else if mode == "direct" {
        (format!("/api/stream/file/{file_id}"), false, "direct".to_owned(), 0.0)
    } else {
        let dir = session_dir(&state, &session_id, remote);
        // A whole-film playlist when the client wants one and the segments
        // can be known up front; ffmpeg starts at the one holding `start`.
        let bounds = if req.vod_hls { vod_bounds(&path, mode, p.duration).await } else { None };
        let (child, how, vod) = match bounds {
            Some(bounds) => {
                let mut v = Vod {
                    bounds,
                    probe: p.clone(),
                    path: path.clone(),
                    audio,
                    mode: mode.to_owned(),
                    req: req.clone(),
                    attempt: std::sync::atomic::AtomicUsize::new(0),
                    from: Mutex::new(0),
                    restarting: tokio::sync::Mutex::new(()),
                    runs: Mutex::new(Vec::new()),
                    scales: std::sync::OnceLock::new(),
                    subs: std::sync::OnceLock::new(),
                    bandwidth: if mode == "remux" { p.bitrate } else { vod_bitrate(&p, &req) },
                    size: if mode == "remux" { (p.width, p.height) } else { vod_size(&p, &req) },
                };
                let seg = v.segment_at(start);
                v.runs.lock().unwrap().push((seg, std::time::SystemTime::now()));
                let (child, how, attempt) = start_ffmpeg_with(&p, &path, v.seek_for(seg), audio, mode, &dir, &req, Some(VodStart { seg, fresh: true, first_attempt: 0 })).await?;
                v.attempt = std::sync::atomic::AtomicUsize::new(attempt);
                v.from = Mutex::new(seg);
                (child, how, Some(v))
            }
            None => {
                let (child, how) = start_ffmpeg(&p, &path, start, audio, mode, &dir, &req).await?;
                (child, how, None)
            }
        };
        vod_on = vod.is_some();
        state.sessions.insert(Arc::new(Session {
            id: session_id.clone(),
            user: user.id,
            dir,
            child: Mutex::new(Some(child)),
            last_access: Mutex::new(Instant::now()),
            remote: remote.then(|| path.clone()),
            title_id,
            episode_id,
            torrent: torrent.clone(),
            feed: Some(feed.clone()),
            private,
            vod,
            ram: remote,
            played: std::sync::atomic::AtomicUsize::new(0),
            paused: std::sync::atomic::AtomicBool::new(false),
            subs_dir: remote.then(|| remote_subs_dir(&state, &path)),
        }));
        // A VOD stream's times are the video's: it "starts" at 0.
        // The media playlist itself: iOS refused the master playlist with
        // subtitle renditions (CoreMedia -12927), so the app draws the
        // subtitles; master.m3u8 stays served for players that want it.
        let playlist = "index.m3u8";
        (format!("/api/hls/{session_id}/{playlist}"), true, how, if vod_on { 0.0 } else { start })
    };
    tracing::info!(
        "play: session={session_id} mode={mode} how={how} vod={vod_on} remote={remote} codec={} tag={} pix_fmt={} {}x{} hdr={} dovi_only={} format={}",
        p.video_codec, p.video_tag, p.pix_fmt, p.width, p.height, p.hdr, p.dovi_only, p.format
    );
    let audio_tracks = p
        .audio
        .iter()
        .map(|(i, s)| MediaTrack {
            index: *i,
            language: tag(s, "language"),
            title: tag(s, "title"),
            codec: sv(s, "codec_name"),
            channels: s.get("channels").and_then(Value::as_u64).map(|c| c as u32),
            default: disposition(s, "default"),
            forced: false,
            url: None,
            image: false,
        })
        .collect();
    let subtitles = p
        .subs
        .iter()
        .map(|(i, s)| {
            let codec = sv(s, "codec_name");
            let image = is_image_sub(&codec);
            MediaTrack {
                index: *i,
                language: tag(s, "language"),
                title: tag(s, "title"),
                codec,
                channels: None,
                default: disposition(s, "default"),
                forced: disposition(s, "forced"),
                // Streams that start partway in count time from there; the cues shift to match.
                url: (!image).then(|| {
                    let base = if remote { format!("/api/stream/remote/{session_id}/sub/{i}") } else { format!("/api/stream/file/{file_id}/sub/{i}") };
                    if stream_start > 0.0 { format!("{base}?offset={stream_start:.3}") } else { base }
                }),
                image,
            }
        })
        .collect();
    // Subtitle files saved next to the video (found there, or downloaded by Matinee).
    let mut subtitles: Vec<MediaTrack> = subtitles;
    if !remote {
        let saved: Vec<(i64, String, bool, bool, String)> = sqlx::query_as("SELECT id, language, hi, forced, provider FROM subtitle_files WHERE media_file_id = ? ORDER BY language, forced")
            .bind(file_id)
            .fetch_all(&state.db)
            .await?;
        for (k, (id, lang, hi, forced, provider)) in saved.into_iter().enumerate() {
            let base = format!("/api/subtitles/saved/{id}/vtt");
            subtitles.push(MediaTrack {
                index: 2000 + k,
                language: lang.clone(),
                title: format!("{}{}{} · {}", crate::subtitles::language_name(&lang), if hi { " SDH" } else { "" }, if forced { " (forced)" } else { "" }, if provider == "disk" { "file".to_owned() } else { provider }),
                codec: "saved".into(),
                channels: None,
                default: false,
                forced,
                url: Some(if stream_start > 0.0 { format!("{base}?offset={stream_start:.3}") } else { base }),
                image: false,
            });
        }
    }
    // Remote text subtitles are extracted on demand in remote_subtitle() so
    // starting playback doesn't compete with a full-file download over Premiumize.
    // A whole-film stream offers its text subtitles in the master playlist
    // (AVKit's own menu); the file's own are read out now, in one pass, so
    // picking one shows it straight away.
    if vod_on {
        if let Some(s) = state.sessions.get(&session_id)
            && let Some(v) = &s.vod
        {
            let list = subtitles
                .iter()
                .filter(|t| !t.image)
                .filter_map(|t| {
                    let name = if !t.title.is_empty() {
                        t.title.clone()
                    } else if !t.language.is_empty() {
                        crate::subtitles::language_name(&t.language).to_owned()
                    } else {
                        format!("Subtitles {}", t.index + 1)
                    };
                    t.url.clone().map(|url| VodSub { name, language: t.language.clone(), default: t.default, forced: t.forced, url })
                })
                .collect();
            let _ = v.subs.set(list);
        }
        if !remote {
            let text: Vec<usize> = p.subs.iter().filter(|(_, s)| !is_image_sub(&sv(s, "codec_name"))).map(|(i, _)| *i).collect();
            extract_local_subs(path.clone(), state.config.data_dir.join("subtitles"), file_id, text);
        }
    }
    let t = match title_id {
        Some(t) => sqlx::query("SELECT title, poster, fanart FROM titles WHERE id = ?").bind(t).fetch_optional(&state.db).await?,
        None => None,
    };
    let (subtitle, next, prev, next_source, previous_source) = match episode_id {
        Some(e) => {
            let ep = sqlx::query("SELECT title_id, season, number, name FROM episodes WHERE id = ?").bind(e).fetch_one(&state.db).await?;
            let (tid, season, number): (i64, i64, i64) = (ep.get("title_id"), ep.get("season"), ep.get("number"));
            let key = season * 10000 + number;
            let neighbour = |next: bool| {
                let (cmp, order) = if next { (">", "ASC") } else { ("<", "DESC") };
                format!(
                    "SELECT e.id FROM episodes e WHERE e.title_id = ? AND e.season > 0 AND e.season * 10000 + e.number {cmp} ?
                     AND EXISTS (SELECT 1 FROM media_files f WHERE f.episode_id = e.id AND f.present = 1)
                     ORDER BY e.season * 10000 + e.number {order} LIMIT 1"
                )
            };
            let on_drive_next: Option<i64> = sqlx::query_scalar(&neighbour(true)).bind(tid).bind(key).fetch_optional(&state.db).await?;
            let on_drive_prev: Option<i64> = sqlx::query_scalar(&neighbour(false)).bind(tid).bind(key).fetch_optional(&state.db).await?;
            // Streaming a pack: its neighbouring episodes play from the same
            // release, unless the drive has a nearer one (or that same one).
            let (mut next, mut prev, mut next_source, mut previous_source) = (on_drive_next, on_drive_prev, None, None);
            if !in_pack.is_empty() {
                let all: Vec<(i64, i64, i64)> = sqlx::query_as("SELECT id, season, number FROM episodes WHERE title_id = ? AND season > 0").bind(tid).fetch_all(&state.db).await?;
                let order = |id: i64| all.iter().find(|e| e.0 == id).map(|e| e.1 * 10000 + e.2);
                let packed: Vec<(i64, i64)> = all.iter().filter(|e| in_pack.contains(&(e.1, e.2))).map(|e| (e.1 * 10000 + e.2, e.0)).collect();
                if let Some(&(k, id)) = packed.iter().filter(|(k, _)| *k > key).min() {
                    if on_drive_next.and_then(order).is_none_or(|d| d > k) {
                        (next, next_source) = (Some(id), req.source.clone());
                    }
                }
                if let Some(&(k, id)) = packed.iter().filter(|(k, _)| *k < key).max() {
                    if on_drive_prev.and_then(order).is_none_or(|d| d < k) {
                        (prev, previous_source) = (Some(id), req.source.clone());
                    }
                }
            }
            (Some(format!("S{season:02}E{number:02} · {}", ep.get::<String, _>("name"))), next, prev, next_source, previous_source)
        }
        None => (None, None, None, None, None),
    };
    let subtitle_language = wanted_subtitles(&state, user.id).await;
    let audio_lang = p.audio.get(audio).map(|(_, s)| tag(s, "language")).unwrap_or_default();
    let subtitle_pick = pick_subtitle(&subtitles, &subtitle_language, &audio_lang);
    // Incognito: the journal doesn't learn what was played either.
    if private {
        tracing::info!(mode, how = %how, "playing privately");
    } else {
        tracing::info!(file = file_id, mode, how = %how, "playing {path}: {reason}");
    }
    Ok(PlayInfo {
        session: session_id,
        method: mode.into(),
        reason: if mode == "direct" { reason } else { format!("{reason} ({how})") },
        url,
        hls,
        start: stream_start,
        resume: start,
        vod: vod_on,
        duration: p.duration,
        audio: audio_tracks,
        audio_selected: audio,
        subtitles,
        title: t.as_ref().map(|r| r.get::<String, _>("title")).unwrap_or_default(),
        subtitle,
        title_id,
        episode_id,
        file_id,
        next_episode: next,
        previous_episode: prev,
        next_source,
        previous_source,
        poster: t.as_ref().and_then(|r| r.get("poster")),
        fanart: t.as_ref().and_then(|r| r.get("fanart")),
        width: p.width,
        height: p.height,
        subtitle_pick,
        subtitle_language,
    })
}

/// The person's subtitle language when they want subtitles on ("eng"), else
/// "". Their own choice, else the server's first subtitle language.
pub async fn wanted_subtitles(state: &AppState, user_id: i64) -> String {
    let row: Option<(String, String)> = sqlx::query_as("SELECT subtitles, subtitle_language FROM users WHERE id = ?").bind(user_id).fetch_optional(&state.db).await.ok().flatten();
    match row {
        Some((on, lang)) if on == "on" => {
            let lang = if lang.trim().is_empty() { state.settings.list("subtitles.languages").into_iter().next().unwrap_or_else(|| "eng".into()) } else { lang };
            crate::subtitles::files::lang3(&lang).unwrap_or(lang)
        }
        _ => String::new(),
    }
}

/// The subtitle to start with. With a language wanted: the file's own text
/// track in it (full before forced, plain before SDH, the file's default
/// first), then a saved one, then a picture one. Without: forced subtitles
/// in the audio's language (the foreign bits of an English film). Never the
/// file's default track just for being default (a MULTi release flags its
/// French subtitles default).
pub fn pick_subtitle(subs: &[MediaTrack], want: &str, audio_lang: &str) -> Option<usize> {
    let lang_of = |t: &MediaTrack| crate::subtitles::files::lang3(&t.language).unwrap_or_default();
    let sdh = |t: &MediaTrack| {
        let l = t.title.to_lowercase();
        l.contains("sdh") || l.contains("hearing") || l.split(|c: char| !c.is_alphanumeric()).any(|w| w == "hi" || w == "cc")
    };
    let rank = |t: &MediaTrack| (t.image, t.codec == "saved", t.forced, sdh(t), !t.default, t.index);
    if !want.is_empty() {
        let mut best: Vec<&MediaTrack> = subs.iter().filter(|t| lang_of(t) == want).collect();
        best.sort_by_key(|t| rank(t));
        // Forced-only is not "subtitles on": None, and the player looks
        // online for a full one.
        return best.iter().find(|t| !t.forced).map(|t| t.index);
    }
    let audio = crate::subtitles::files::lang3(audio_lang).unwrap_or_default();
    let mut forced: Vec<&MediaTrack> = subs.iter().filter(|t| t.forced && (audio.is_empty() || lang_of(t) == audio || lang_of(t).is_empty())).collect();
    forced.sort_by_key(|t| rank(t));
    forced.first().map(|t| t.index)
}


const VIDEO_EXT: &[&str] = &["mkv", "mp4", "m4v", "avi", "webm", "ts", "m2ts", "mov", "wmv", "mpg"];

/// A release on Premiumize: the file in it to play, as a direct link.
/// The last part: the episodes (season, number) in the release, for Up Next.
type Resolved = (i64, String, Option<i64>, Option<i64>, Option<Arc<crate::torrent_stream::TorrentFile>>, Vec<(i64, i64)>);

/// A release to stream: from Premiumize when it has it, else as a torrent through qBittorrent.
async fn resolve_remote(state: &AppState, req: &PlayRequest, src: &SourceRef, feed: &str, user: i64, private: bool) -> AppResult<Resolved> {
    let (title_id, episode_id) = match (req.episode_id, req.title_id) {
        (Some(e), _) => (sqlx::query_scalar("SELECT title_id FROM episodes WHERE id = ?").bind(e).fetch_optional(&state.db).await?, Some(e)),
        (None, t) => (t, None),
    };
    let episode: Option<(i64, i64)> = match episode_id {
        Some(e) => Some(sqlx::query_as("SELECT season, number FROM episodes WHERE id = ?").bind(e).fetch_one(&state.db).await?),
        None => None,
    };
    let src = crate::indexers::resolve_source(state, src).await.map_err(|e| bad(format!("Couldn't get the link for that release: {e:#}")))?;
    let link = src.magnet.clone().or(src.download.clone()).ok_or_else(|| bad("That release has no link."))?;
    let key = crate::debrid::key(state);
    let mut why_not_debrid = String::new();
    if !key.is_empty() {
        match state.debrid.api.directdl(&key, &link).await {
            Ok(files) => {
                let videos: Vec<&crate::premiumize::RemoteFile> = files
                    .iter()
                    .filter(|f| f.path.rsplit('.').next().is_some_and(|x| VIDEO_EXT.contains(&x.to_lowercase().as_str())))
                    .filter(|f| !f.path.to_lowercase().contains("sample") || files.len() == 1)
                    .collect();
                let pick = match episode {
                    Some((season, number)) => videos
                        .iter()
                        .find(|f| crate::library::scan::episode_number(f.path.rsplit('/').next().unwrap_or(&f.path)) == Some((season, number)))
                        .or_else(|| if videos.len() == 1 { videos.first() } else { None })
                        .copied()
                        .ok_or_else(|| bad(format!("S{season:02}E{number:02} isn't in that release.")))?,
                    None => videos.iter().max_by_key(|f| f.size).copied().ok_or_else(|| bad("No video in that release."))?,
                };
                if private {
                    // Incognito: a cloud copy fetched for this is no longer
                    // needed (the link plays from Premiumize's cache): remove it.
                    let hash = src.infohash.clone().or_else(|| crate::premiumize::magnet_hash(&link)).map(|h| h.to_lowercase()).unwrap_or_default();
                    let (state, key, link) = (state.clone(), key.clone(), link.clone());
                    tokio::spawn(async move { crate::debrid::forget_private(&state, &key, &link, &hash).await });
                    tracing::info!("streaming privately from Premiumize");
                } else {
                    tracing::info!("streaming {} from Premiumize ({})", pick.path, src.title);
                }
                let in_pack: Vec<(i64, i64)> = videos.iter().filter_map(|f| crate::library::scan::episode_number(f.path.rsplit('/').next().unwrap_or(&f.path))).collect();
                return Ok((0, pick.link.clone(), title_id, episode_id, None, in_pack));
            }
            Err(e) => why_not_debrid = e.to_string(),
        }
        if req.debrid_only {
            return Err(bad(format!("Premiumize doesn't have that one ready ({why_not_debrid}). Pick one marked Ready.")));
        }
        // Not cached: Premiumize fetches it into the cloud (cloud only:
        // nothing is ever written to the drive) and the player asks again
        // until it's there. Streaming never downloads through qBittorrent
        // while there's a Premiumize account.
        return Err(fetch_to_cloud(state, &src, &link, why_not_debrid, user, private).await);
    }
    if req.debrid_only {
        return Err(bad("Streams here come from Premiumize only: add its key in Server Settings › Downloads."));
    }
    // No Premiumize account: stream the torrent while qBittorrent downloads it
    // in order (removed again once nothing plays it, torrent_stream::sweep).
    let file = crate::torrent_stream::start(state, &src, episode)
        .await
        .map_err(|e| bad(format!("Couldn't stream that torrent: {e:#}{}", if why_not_debrid.is_empty() { String::new() } else { format!(" (Premiumize: {why_not_debrid})") })))?;
    let port = state.config.listen.rsplit(':').next().unwrap_or("8797").to_owned();
    Ok((0, format!("http://127.0.0.1:{port}/api/stream/feed/{feed}"), title_id, episode_id, Some(file), Vec::new()))
}

/// A release Premiumize doesn't have yet: its cloud-only transfer (started
/// now, or the one already running), as "still fetching", or why it can't.
async fn fetch_to_cloud(state: &AppState, src: &SourceRef, link: &str, why_not_cached: String, user: i64, private: bool) -> AppError {
    let hash = src.infohash.clone().or_else(|| crate::premiumize::magnet_hash(link)).map(|h| h.to_lowercase());
    let find = || async {
        sqlx::query_as::<_, (String, String, f64, Option<String>)>(
            "SELECT state, name, cloud_progress, error FROM debrid_downloads
             WHERE provider = ? AND (src = ? OR (hash IS NOT NULL AND lower(hash) = ?)) ORDER BY id DESC LIMIT 1",
        )
        .bind(crate::debrid::PROVIDER)
        .bind(link)
        .bind(hash.clone().unwrap_or_default())
        .fetch_optional(&state.db)
        .await
    };
    let row = match find().await {
        Ok(r) => r,
        Err(e) => return AppError::Internal(e.into()),
    };
    match row {
        Some((st, name, progress, _)) if st == "cloud" => AppError::Fetching { name, progress },
        // Finished in the cloud but Premiumize's cache check still says no: a moment more.
        Some((st, name, _, _)) if st == "in_cloud" || st == "completed" || st == "downloading" => AppError::Fetching { name, progress: 1.0 },
        Some((st, name, _, error)) if st == "failed" => bad(format!("Premiumize couldn't get {name}: {}. Pick another release.", error.unwrap_or_default())),
        _ => match crate::downloads::add_debrid(state, user, link, hash.clone(), crate::torrent_stream::CATEGORY, true, private).await {
            Ok(_) => AppError::Fetching { name: src.title.clone(), progress: 0.0 },
            Err(e) => bad(format!("Premiumize doesn't have that release ({why_not_cached}) and couldn't fetch it: {e:#}. Pick another release.")),
        },
    }
}

/// For passing debrid files through: no overall timeout (a film takes hours), only to connect.
static STREAM_HTTP: std::sync::LazyLock<reqwest::Client> = std::sync::LazyLock::new(|| reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).build().expect("HTTP client"));

static REMOTE_PROBES: std::sync::LazyLock<Mutex<HashMap<String, Value>>> = std::sync::LazyLock::new(Default::default);

/// ffprobe over HTTP (remembered for the session's life of the server).
async fn probe_url(url: &str, timeout_secs: u64) -> AppResult<Probe> {
    if let Some(v) = REMOTE_PROBES.lock().unwrap().get(url) {
        return Ok(parse_probe(v));
    }
    let out = tokio::time::timeout(
        Duration::from_secs(timeout_secs),
        tokio::process::Command::new(ffprobe()).args(["-v", "error", "-rw_timeout", &(timeout_secs * 1_000_000).to_string(), "-print_format", "json", "-show_format", "-show_streams", url]).kill_on_drop(true).output(),
    )
    .await
    .map_err(|_| bad("The stream took too long to open."))?
    .map_err(|e| anyhow::anyhow!("can't run ffprobe: {e}"))?;
    if !out.status.success() {
        return Err(bad(format!("Can't read the stream: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    let json: Value = serde_json::from_slice(&out.stdout).map_err(anyhow::Error::from)?;
    let mut cache = REMOTE_PROBES.lock().unwrap();
    if cache.len() > 200 {
        cache.clear();
    }
    cache.insert(url.to_owned(), json.clone());
    Ok(parse_probe(&json))
}

fn remote_session(state: &AppState, user: &User, id: &str) -> AppResult<(Arc<Session>, String)> {
    let s = state.sessions.get(id).ok_or(AppError::NotFound)?;
    if s.user != user.id && user.role != Role::Owner {
        return Err(AppError::Forbidden);
    }
    let url = s.remote.clone().ok_or(AppError::NotFound)?;
    s.touch();
    Ok((s, url))
}

/// `?k=`: the session's own secret, standing in for the sign-in.
#[derive(serde::Deserialize)]
struct StreamKey {
    k: Option<String>,
}

/// The debrid file, passed through with byte ranges (so the browser can seek, and canvas crop works).
async fn remote_file(State(state): State<AppState>, user: Result<User, AppError>, Path(id): Path<String>, axum::extract::Query(key): axum::extract::Query<StreamKey>, req: Request) -> AppResult<Response> {
    let keyed = state.sessions.get(&id).filter(|s| key.k.is_some() && s.feed.is_some() && s.feed == key.k);
    let (s, url) = match keyed {
        Some(s) => {
            s.touch();
            let url = s.remote.clone().ok_or(AppError::NotFound)?;
            (s, url)
        }
        None => remote_session(&state, &user?, &id)?,
    };
    if let Some(t) = s.torrent.clone() {
        let s2 = s.clone();
        return Ok(crate::torrent_stream::serve(state, t, req.headers(), move || s2.touch()));
    }
    // Read ahead in big blocks: the CDN is slow to start at each new spot,
    // and AVPlayer reads in small pieces after a seek (remote_cache.rs).
    let file = crate::remote_cache::open(&url, &STREAM_HTTP).await.map_err(|e| anyhow::anyhow!("can't reach Premiumize: {e:#}"))?;
    // Premiumize's CDN says application/octet-stream and our URL has no
    // extension: iOS (AVPlayer) then refuses the file ("Cannot Open").
    let name = url.split(['?', '#']).next().unwrap_or(&url).rsplit('/').next().unwrap_or("");
    let ctype = crate::torrent_stream::content_type(name);
    let s2 = s.clone();
    Ok(file.serve(req.headers(), ctype, move || s2.touch()))
}

/// ffmpeg's reads of a streaming torrent (by the session's secret; ffmpeg can't sign in).
async fn feed_file(State(state): State<AppState>, Path(secret): Path<String>, req: Request) -> AppResult<Response> {
    let s = state.sessions.by_feed(&secret).ok_or(AppError::NotFound)?;
    let t = s.torrent.clone().ok_or(AppError::NotFound)?;
    let s2 = s.clone();
    Ok(crate::torrent_stream::serve(state, t, req.headers(), move || s2.touch()))
}

/// How a streaming torrent is coming along (the player shows it while it starts).
async fn torrent_status(State(state): State<AppState>, user: User, Path(hash): Path<String>) -> AppResult<Json<Value>> {
    grown_up(&user)?;
    if !(hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit())) {
        return Err(AppError::NotFound);
    }
    Ok(Json(crate::torrent_stream::status(&state, &hash.to_lowercase()).await?))
}

async fn remote_subtitle(State(state): State<AppState>, user: User, Path((id, n)): Path<(String, String)>, q: axum::extract::Query<SubQuery>) -> AppResult<Response> {
    let (s, url) = remote_session(&state, &user, &id)?;
    let n: usize = n.trim_end_matches(".vtt").parse().map_err(|_| AppError::NotFound)?;
    let dir = remote_subs_dir(&state, &url);
    let cache = dir.join(format!("{n}.vtt"));
    // Start extraction on demand if it hasn't started yet (so playing without
    // embedded subtitles doesn't download the whole remote file in parallel).
    if tokio::fs::metadata(&cache).await.is_err() && tokio::fs::metadata(dir.join("failed")).await.is_err() {
        let text: Vec<usize> = REMOTE_PROBES
            .lock()
            .unwrap()
            .get(&url)
            .map(parse_probe)
            .map(|p| p.subs.iter().filter(|(_, s)| !is_image_sub(&sv(s, "codec_name"))).map(|(i, _)| *i).collect())
            .unwrap_or_else(|| vec![n]);
        extract_remote_subs(url.clone(), dir.clone(), text);
    }
    // The file's background job reads them all in one pass; wait for it.
    let deadline = Instant::now() + Duration::from_secs(240);
    while tokio::fs::metadata(&cache).await.is_err() && Instant::now() < deadline {
        if tokio::fs::metadata(dir.join("failed")).await.is_ok() {
            break;
        }
        s.touch();
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    if tokio::fs::metadata(&cache).await.is_err() {
        // Still coming (a torrent has to finish first); try again next time.
        return Err(AppError::NotFound);
    }
    vtt_response(&url, n, &cache, q.offset, q.hls).await
}

/// Where a remote file's subtitles go: by file (the link without its query), so
/// they outlive the session (seeks and track changes start new ones).
fn remote_subs_dir(state: &AppState, url: &str) -> PathBuf {
    // In memory, named by a random id (never the link or the file's name);
    // which link it belongs to is known only to this running server.
    let key = url.split('?').next().unwrap_or(url).to_owned();
    let mut m = SUB_DIRS.lock().unwrap();
    let id = m.entry(key).or_insert_with(|| crate::auth::new_token()[..16].to_owned()).clone();
    state.config.ram_dir.join(format!("subs-{id}"))
}

/// Link → its subtitles' random folder id (memory only).
static SUB_DIRS: std::sync::LazyLock<Mutex<HashMap<String, String>>> = std::sync::LazyLock::new(Default::default);

fn forget_subs_dir(dir: &std::path::Path) {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    SUB_DIRS.lock().unwrap().retain(|_, id| format!("subs-{id}") != name);
}

static SUB_JOBS: std::sync::LazyLock<Mutex<std::collections::HashSet<PathBuf>>> = std::sync::LazyLock::new(Default::default);

/// Pulls every text subtitle of a remote file in one read (they're spread through the whole file).
fn extract_remote_subs(url: String, dir: PathBuf, subs: Vec<usize>) {
    if subs.is_empty() || dir.join(format!("{}.vtt", subs[0])).exists() || !SUB_JOBS.lock().unwrap().insert(dir.clone()) {
        return;
    }
    tokio::spawn(async move {
        let _ = tokio::fs::remove_file(dir.join("failed")).await;
        let _ = tokio::fs::create_dir_all(&dir).await;
        let mut cmd = tokio::process::Command::new(ffmpeg());
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-reconnect", "1", "-rw_timeout", "20000000", "-i", &url]);
        for n in &subs {
            cmd.args(["-map", &format!("0:s:{n}"), "-f", "webvtt", "-y"]).arg(dir.join(format!("{n}.part")));
        }
        let ok = cmd.kill_on_drop(true).output().await.is_ok_and(|o| o.status.success());
        if ok {
            for n in &subs {
                let _ = tokio::fs::rename(dir.join(format!("{n}.part")), dir.join(format!("{n}.vtt"))).await;
            }
        } else {
            let _ = tokio::fs::write(dir.join("failed"), b"").await;
        }
        SUB_JOBS.lock().unwrap().remove(&dir);
    });
}

/// A file's text subtitles as WebVTT, all in one read of the file, into the
/// cache the subtitle endpoint uses (`<file id>-<n>.vtt`).
fn extract_local_subs(path: String, dir: PathBuf, file_id: i64, subs: Vec<usize>) {
    let missing: Vec<usize> = subs.into_iter().filter(|n| !dir.join(format!("{file_id}-{n}.vtt")).exists()).collect();
    let key = dir.join(format!("{file_id}-all"));
    if missing.is_empty() || !SUB_JOBS.lock().unwrap().insert(key.clone()) {
        return;
    }
    tokio::spawn(async move {
        let _ = tokio::fs::create_dir_all(&dir).await;
        let mut cmd = tokio::process::Command::new(ffmpeg());
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i", &path]);
        for n in &missing {
            cmd.args(["-map", &format!("0:s:{n}"), "-f", "webvtt", "-y"]).arg(dir.join(format!("{file_id}-{n}.part")));
        }
        if cmd.kill_on_drop(true).output().await.is_ok_and(|o| o.status.success()) {
            for n in &missing {
                let done = dir.join(format!("{file_id}-{n}.vtt"));
                if !done.exists() {
                    let _ = tokio::fs::rename(dir.join(format!("{file_id}-{n}.part")), done).await;
                }
            }
        }
        for n in &missing {
            let _ = tokio::fs::remove_file(dir.join(format!("{file_id}-{n}.part"))).await;
        }
        SUB_JOBS.lock().unwrap().remove(&key);
    });
}

/// Where the player was when it closed, sent with the stop so the last
/// resume point can't arrive after the session is gone.
#[derive(serde::Deserialize, Default)]
struct StopAt {
    file_id: Option<i64>,
    position: Option<f64>,
    duration: Option<f64>,
}

async fn stop(State(state): State<AppState>, user: User, Path(session): Path<String>, axum::extract::Query(at): axum::extract::Query<StopAt>) -> StatusCode {
    if let Some(s) = state.sessions.get(&session).filter(|s| s.user == user.id || user.role == Role::Owner) {
        if s.user == user.id
            && let Some(position) = at.position
        {
            let r = ProgressReport { file_id: at.file_id.unwrap_or(0), position, duration: at.duration.unwrap_or(0.0), ended: false, session: Some(session.clone()) };
            if let Err(e) = record_progress(&state, &user, &r).await {
                tracing::warn!("last resume point of {session}: {e:?}");
            }
        }
        state.sessions.stop(&session);
    }
    StatusCode::NO_CONTENT
}

async fn file_path(state: &AppState, id: i64) -> AppResult<String> {
    sqlx::query_scalar("SELECT path FROM media_files WHERE id = ? AND present = 1").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)
}

/// The file itself, with byte ranges (direct play).
async fn direct(State(state): State<AppState>, user: User, Path(id): Path<i64>, req: Request) -> AppResult<Response> {
    file_allowed(&state, &user, id).await?;
    let path = file_path(&state, id).await?;
    let res = tower_http::services::ServeFile::new(path).oneshot(req).await.map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(res.map(Body::new).into_response())
}

/// A text subtitle stream as WebVTT, cached.
#[derive(serde::Deserialize, Default)]
struct SubQuery {
    #[serde(default)]
    offset: f64,
    /// For an HLS subtitle playlist (iOS): the timestamp map AVPlayer wants.
    #[serde(default)]
    hls: bool,
}

/// WebVTT for an HLS subtitle rendition: cue times are the film's, as the
/// VOD stream's are, so time 0 maps to media time 0.
pub fn hls_vtt(body: &str) -> String {
    let mut lines = body.splitn(2, '\n');
    let head = lines.next().unwrap_or("WEBVTT").trim_end();
    let rest = lines.next().unwrap_or("");
    format!("{head}\nX-TIMESTAMP-MAP=MPEGTS:0,LOCAL:00:00:00.000\n{rest}")
}

async fn subtitle(State(state): State<AppState>, user: User, Path((id, n)): Path<(i64, String)>, q: axum::extract::Query<SubQuery>) -> AppResult<Response> {
    file_allowed(&state, &user, id).await?;
    let n: usize = n.trim_end_matches(".vtt").parse().map_err(|_| AppError::NotFound)?;
    let path = file_path(&state, id).await?;
    let cache = state.config.data_dir.join("subtitles").join(format!("{id}-{n}.vtt"));
    vtt_response(&path, n, &cache, q.offset, q.hls).await
}

/// Extracts subtitle stream `n` as WebVTT (cached), shifted for streams starting at `offset`.
pub async fn vtt_response(input: &str, n: usize, cache: &std::path::Path, offset: f64, hls: bool) -> AppResult<Response> {
    if tokio::fs::metadata(cache).await.is_err() {
        tokio::fs::create_dir_all(cache.parent().unwrap()).await?;
        // Write beside it and rename, so a second request never reads half a file.
        let tmp = cache.with_extension(format!("{}.tmp", crate::auth::new_token()[..8].to_owned()));
        let mut cmd = tokio::process::Command::new(ffmpeg());
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
        if input.starts_with("http") {
            cmd.args(["-reconnect", "1", "-rw_timeout", "20000000"]);
        }
        let out = cmd
            .args(["-i", input, "-map", &format!("0:s:{n}"), "-f", "webvtt", "-y"])
            .arg(&tmp)
            .output()
            .await
            .map_err(|e| anyhow::anyhow!("can't run ffmpeg: {e}"))?;
        if !out.status.success() {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(bad(format!("Couldn't read that subtitle: {}", String::from_utf8_lossy(&out.stderr).trim())));
        }
        tokio::fs::rename(&tmp, cache).await?;
    }
    let body = tokio::fs::read_to_string(cache).await?;
    let body = if offset > 0.0 { shift_vtt(&body, offset) } else { body };
    let body = if hls { hls_vtt(&body) } else { body };
    Ok(([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], body).into_response())
}

fn vtt_time(t: &str) -> Option<f64> {
    let mut secs = 0.0;
    for part in t.trim().split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(secs)
}

fn fmt_vtt_time(t: f64) -> String {
    let ms = (t * 1000.0).round() as i64;
    format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// Moves every cue `offset` seconds earlier, dropping the ones that end before 0.
pub fn shift_vtt(body: &str, offset: f64) -> String {
    let mut out = String::with_capacity(body.len());
    for block in body.replace("\r\n", "\n").split("\n\n") {
        let Some(line) = block.lines().find(|l| l.contains("-->")) else {
            out.push_str(block);
            out.push_str("\n\n");
            continue;
        };
        let (a, rest) = line.split_once("-->").unwrap();
        let mut rest = rest.trim().splitn(2, ' ');
        let (b, settings) = (rest.next().unwrap_or(""), rest.next().unwrap_or(""));
        let (Some(a), Some(b)) = (vtt_time(a), vtt_time(b)) else { continue };
        if b - offset <= 0.0 {
            continue;
        }
        let timing = format!("{} --> {} {settings}", fmt_vtt_time((a - offset).max(0.0)), fmt_vtt_time(b - offset));
        out.push_str(&block.replacen(line, timing.trim_end(), 1));
        out.push_str("\n\n");
    }
    out
}

/// Playlist and segments of a session; waits a little for ones still being written.
async fn hls_file(State(state): State<AppState>, user: User, Path((session, name)): Path<(String, String)>) -> AppResult<Response> {
    let s = state.sessions.get(&session).ok_or(AppError::NotFound)?;
    if s.user != user.id && user.role != Role::Owner {
        return Err(AppError::Forbidden);
    }
    hls_file_of(&s, &name).await
}

/// A playlist or segment of a session; waits a little for ones still being written.
pub async fn hls_file_of(s: &Session, name: &str) -> AppResult<Response> {
    let valid = name == "index.m3u8" || name == "master.m3u8" || (name.starts_with("sub") && name.ends_with(".m3u8")) || name == "init.mp4" || (name.starts_with("seg") && name.ends_with(".m4s") && name[3..name.len() - 4].chars().all(|c| c.is_ascii_digit()));
    if !valid {
        return Err(AppError::NotFound);
    }
    s.touch();
    if let Some(v) = &s.vod {
        let m3u8 = |body: String| ([(header::CONTENT_TYPE, "application/vnd.apple.mpegurl"), (header::CACHE_CONTROL, "no-cache")], body).into_response();
        if name == "index.m3u8" {
            return Ok(m3u8(v.playlist()));
        }
        if name == "master.m3u8" {
            return Ok(m3u8(v.master(&s.dir)));
        }
        if let Some(k) = name.strip_prefix("sub").and_then(|x| x.strip_suffix(".m3u8")).and_then(|x| x.parse::<usize>().ok()) {
            return v.sub_playlist(k).map(m3u8).ok_or(AppError::NotFound);
        }
        if let Some(n) = name.strip_prefix("seg").and_then(|x| x.strip_suffix(".m4s")).and_then(|x| x.parse::<usize>().ok()) {
            if n + 1 >= v.bounds.len() {
                return Err(AppError::NotFound);
            }
            s.vod_ensure(v, n).await?;
        }
    }
    let file = s.dir.join(name);
    let deadline = Instant::now() + Duration::from_secs(20);
    let vod_seg = s.vod.as_ref().zip(name.strip_prefix("seg").and_then(|x| x.strip_suffix(".m4s")).and_then(|x| x.parse::<usize>().ok()));
    loop {
        if let Some((v, n)) = vod_seg
            && !s.vod_ready(v, n)
        {
            if Instant::now() > deadline {
                return Err(AppError::NotFound);
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
            continue;
        }
        if let Ok(mut bytes) = tokio::fs::read(&file).await {
            let seg_n = name.strip_prefix("seg").and_then(|x| x.strip_suffix(".m4s")).and_then(|x| x.parse::<usize>().ok());
            if let (Some(v), Some(n)) = (&s.vod, seg_n) {
                v.fix_segment(&s.dir, n, &mut bytes);
            }
            if s.ram && let Some(n) = seg_n {
                s.ram_played(n);
            }
            let ctype = if name.ends_with(".m3u8") { "application/vnd.apple.mpegurl" } else { "video/mp4" };
            return Ok(([(header::CONTENT_TYPE, ctype), (header::CACHE_CONTROL, "no-cache")], bytes).into_response());
        }
        if Instant::now() > deadline {
            return Err(AppError::NotFound);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Resume point and watched state; 90% counts as watched.
async fn progress(State(state): State<AppState>, user: User, Json(r): Json<ProgressReport>) -> AppResult<StatusCode> {
    if let Some(s) = r.session.as_deref().and_then(|id| state.sessions.get(id)) {
        s.touch();
    }
    record_progress(&state, &user, &r).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn record_progress(state: &AppState, user: &User, r: &ProgressReport) -> AppResult<()> {
    let session = r.session.as_deref().and_then(|id| state.sessions.get(id));
    let (title_id, episode_id): (Option<i64>, Option<i64>) = match session.clone().filter(|s| s.remote.is_some()) {
        Some(s) => (s.title_id, s.episode_id),
        None => {
            let row = sqlx::query("SELECT title_id, episode_id FROM media_files WHERE id = ?").bind(r.file_id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
            (row.get("title_id"), row.get("episode_id"))
        }
    };
    if !user.tracked() || session.as_ref().is_some_and(|s| s.private) {
        // Private mode, or played privately: playback works, but nothing about it is kept.
        return Ok(());
    }
    save_progress(state, user.id, title_id, episode_id, r.position, r.duration, r.ended).await?;
    crate::family::record_play(state, user.id, if episode_id.is_some() { None } else { title_id }, episode_id, "", r.position).await;
    Ok(())
}

/// Resume points start here (seconds); less counts as not started.
pub const RESUME_MIN: f64 = 10.0;

/// Records how far someone got: watched at 90% (or the end), else the
/// position once past 10 seconds. A rewatch of something already watched
/// keeps its watched mark while its new position is saved (Continue
/// Watching shows it; finishing it again counts another play). Every
/// device of the person's hears of the change (watch::WatchFeed).
pub async fn save_progress(state: &AppState, user_id: i64, title_id: Option<i64>, episode_id: Option<i64>, position: f64, duration: f64, ended: bool) -> AppResult<()> {
    let r = ProgressReport { file_id: 0, position, duration, ended, session: None };
    let watched = r.ended || (r.duration > 0.0 && r.position / r.duration >= 0.9);
    let (t, e) = if episode_id.is_some() { (None, episode_id) } else { (title_id, None) };
    if t.is_none() && e.is_none() {
        return Ok(());
    }
    let conflict = if t.is_some() { "(user_id, title_id) WHERE title_id IS NOT NULL" } else { "(user_id, episode_id) WHERE episode_id IS NOT NULL" };
    let now = Utc::now().to_rfc3339();
    if watched {
        sqlx::query(&format!(
            "INSERT INTO watch_state (user_id, title_id, episode_id, played, position, play_count, last_played) VALUES (?, ?, ?, 1, 0, 1, ?)
             ON CONFLICT {conflict} DO UPDATE SET play_count = watch_state.play_count + CASE WHEN watch_state.played = 0 OR watch_state.position > 0 THEN 1 ELSE 0 END,
                played = 1, position = 0, last_played = excluded.last_played"
        ))
        .bind(user_id)
        .bind(t)
        .bind(e)
        .bind(&now)
        .execute(&state.db)
        .await?;
    } else if r.position >= RESUME_MIN {
        sqlx::query(&format!(
            "INSERT INTO watch_state (user_id, title_id, episode_id, played, position, last_played) VALUES (?, ?, ?, 0, ?, ?)
             ON CONFLICT {conflict} DO UPDATE SET position = excluded.position, last_played = excluded.last_played"
        ))
        .bind(user_id)
        .bind(t)
        .bind(e)
        .bind(r.position as i64)
        .bind(&now)
        .execute(&state.db)
        .await?;
    } else {
        return Ok(());
    }
    state.watch.bump(user_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe_of(codec: &str, pix: &str, transfer: &str, format: &str, audio: &str) -> Probe {
        parse_probe(&serde_json::json!({
            "format": {"duration": "100.0", "format_name": format, "bit_rate": "5000000"},
            "streams": [
                {"codec_type": "video", "codec_name": codec, "pix_fmt": pix, "color_transfer": transfer, "width": 3840, "height": 2160},
                {"codec_type": "audio", "codec_name": audio, "channels": 6, "disposition": {"default": 1}},
                {"codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle"},
            ]
        }))
    }

    fn sub(index: usize, language: &str, title: &str, codec: &str, default: bool, forced: bool) -> MediaTrack {
        MediaTrack { index, language: language.into(), title: title.into(), codec: codec.into(), channels: None, default, forced, url: None, image: codec == "hdmv_pgs_subtitle" }
    }

    #[test]
    fn subtitle_picks() {
        // A MULTi release: French flagged default, English full + SDH + forced.
        let multi = vec![
            sub(2, "fre", "VFQ", "subrip", true, false),
            sub(3, "eng", "English (forced)", "subrip", false, true),
            sub(4, "eng", "English SDH", "subrip", false, false),
            sub(5, "eng", "English", "subrip", false, false),
            sub(6, "eng", "", "hdmv_pgs_subtitle", false, false),
        ];
        assert_eq!(pick_subtitle(&multi, "eng", "eng"), Some(5), "plain English text, not the French default");
        assert_eq!(pick_subtitle(&multi, "", "eng"), Some(3), "off: forced for the audio's language");
        assert_eq!(pick_subtitle(&multi, "", "fre"), None);
        // Only French and forced English: nothing (the player looks online).
        let fr = vec![sub(2, "fre", "", "subrip", true, false), sub(3, "en", "", "subrip", false, true)];
        assert_eq!(pick_subtitle(&fr, "eng", "eng"), None);
        // Picture subtitles still count when there's nothing else; saved after the file's own.
        assert_eq!(pick_subtitle(&[sub(6, "eng", "", "hdmv_pgs_subtitle", false, false), sub(2000, "eng", "", "saved", false, false)], "eng", "eng"), Some(2000));
        assert_eq!(pick_subtitle(&[sub(6, "English", "", "hdmv_pgs_subtitle", false, false)], "eng", "eng"), Some(6));
    }

    #[test]
    fn decisions() {
        let chrome = ClientCaps { h264: true, av1: true, vp9: true, opus: true, flac: true, max_height: 2160, ..Default::default() };
        let p = probe_of("h264", "yuv420p", "bt709", "mov,mp4,m4a", "aac");
        assert!(video_ok(&chrome, &p).is_none() && container_ok(&chrome, &p.format));
        let hevc = probe_of("hevc", "yuv420p10le", "smpte2084", "matroska,webm", "eac3");
        assert!(hevc.hdr);
        assert!(video_ok(&chrome, &hevc).unwrap().contains("HEVC"));
        let safari = ClientCaps { h264: true, hevc: true, ac3: true, eac3: true, hdr: true, max_height: 2160, ..Default::default() };
        assert!(video_ok(&safari, &hevc).is_none());
        assert!(!container_ok(&safari, &hevc.format), "Safari can't open MKV: remux");
        let phone = ClientCaps { max_height: 1080, ..safari.clone() };
        assert!(video_ok(&phone, &hevc).unwrap().contains("2160p"));
        assert!(is_image_sub(&sv(&hevc.subs[0].1, "codec_name")));
    }

    #[test]
    fn dolby_vision_profile_5_is_converted() {
        let mut v = serde_json::json!({
            "format": {"duration": "100.0", "format_name": "matroska,webm", "bit_rate": "20000000"},
            "streams": [{"codec_type": "video", "codec_name": "hevc", "pix_fmt": "yuv420p10le", "width": 3840, "height": 2160,
                "side_data_list": [{"side_data_type": "DOVI configuration record", "dv_profile": 5, "dv_bl_signal_compatibility_id": 0}]}]
        });
        let p = parse_probe(&v);
        assert!(p.dovi_only);
        let mpv = ClientCaps { h264: true, hevc: true, hdr: true, mkv: true, ..Default::default() };
        assert!(video_ok(&mpv, &p).unwrap().contains("Dolby Vision"));
        let req = PlayRequest { caps: mpv, ..Default::default() };
        let vk = ffmpeg_args(&p, "/f.mkv", 0.0, 0, "transcode", std::path::Path::new("/tmp/x"), &req, 0).join(" ");
        assert!(vk.contains("hevc_vulkan") && vk.contains("color_trc=smpte2084") && vk.contains("40000000"), "HDR10 for an HDR screen: {vk}");
        let sdr = PlayRequest { caps: ClientCaps { h264: true, max_height: 1080, ..Default::default() }, ..Default::default() };
        let vk = ffmpeg_args(&p, "/f.mkv", 0.0, 0, "transcode", std::path::Path::new("/tmp/x"), &sdr, 0).join(" ");
        assert!(vk.contains("h264_vulkan") && vk.contains("colorspace=bt709"), "SDR elsewhere: {vk}");
        // Profile 8.1 (HDR10 underneath) plays as HDR10.
        v["streams"][0]["side_data_list"][0]["dv_bl_signal_compatibility_id"] = 1.into();
        assert!(!parse_probe(&v).dovi_only);
    }

    #[test]
    fn args_use_the_gpu_first_then_fall_back() {
        let hevc = probe_of("hevc", "yuv420p10le", "smpte2084", "matroska,webm", "eac3");
        let req = PlayRequest { caps: ClientCaps { h264: true, max_height: 1080, ..Default::default() }, ..Default::default() };
        let out = std::path::Path::new("/tmp/x");
        let vk = ffmpeg_args(&hevc, "/f.mkv", 30.0, 0, "transcode", out, &req, 0).join(" ");
        assert!(vk.contains("h264_vulkan") && vk.contains("tonemapping=bt.2390") && vk.contains("-ss 30.000"), "{vk}");
        let cpu = ffmpeg_args(&hevc, "/f.mkv", 0.0, 0, "transcode", out, &req, 2).join(" ");
        assert!(cpu.contains("libx264") && cpu.contains("tonemapx"), "{cpu}");
        let remux = ffmpeg_args(&hevc, "/f.mkv", 0.0, 0, "remux", out, &req, 0).join(" ");
        assert!(remux.contains("-c:v copy") && remux.contains("hvc1") && remux.contains("-c:a aac"), "{remux}");
        let burn = PlayRequest { burn_subtitle: Some(0), ..req };
        let b = ffmpeg_args(&hevc, "/f.mkv", 0.0, 0, "transcode", out, &burn, 0).join(" ");
        assert!(b.contains("[0:v:0][0:s:0]overlay") && b.contains("-map [v]"), "{b}");
    }
}

#[cfg(test)]
mod vtt_tests {
    use super::shift_vtt;

    #[test]
    fn shifts_and_drops_cues() {
        let vtt = "WEBVTT\n\n00:30.998 --> 00:32.966\nBefore\n\n01:05.000 --> 01:10.500 line:90%\nAfter\n";
        let out = shift_vtt(vtt, 60.0);
        assert!(out.starts_with("WEBVTT\n\n"));
        assert!(!out.contains("Before"));
        assert!(out.contains("00:00:05.000 --> 00:00:10.500 line:90%\nAfter"));
    }
}
