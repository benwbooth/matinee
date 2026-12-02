//! Syncing by the words actually spoken (the way duet syncs audiobooks):
//! Whisper (whisper.cpp on the GPU through Vulkan) writes down what's said,
//! with the time of every word; each stretch of that is found in the
//! subtitle's text through an index of 4-word phrases and matched word by
//! word, so every line gets the time it's really said. Intros, recaps, ad
//! cuts and lines the subtitle doesn't have don't throw it off.
//!
//! The transcript is kept (per file), so syncing another subtitle for the
//! same video, or writing subtitles when none can be found, needs no second
//! listen.

use super::files::Video;
use super::text::Cue;
use crate::AppState;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub word: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// One transcription at a time (the GPU is shared with playback).
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn whisper_cli() -> String {
    std::env::var("MATINEE_WHISPER").unwrap_or_else(|_| "whisper-cli".into())
}

/// The model file, when there is one (Whisper is skipped without it).
pub fn model(state: &AppState) -> Option<PathBuf> {
    let p = PathBuf::from(state.settings.text("subtitles.whisper_model"));
    (!p.as_os_str().is_empty() && p.is_file()).then_some(p)
}

/// Lower-case words with apostrophes kept; text in brackets (sound tags) and
/// speaker labels are left out, since they're never heard.
pub fn words(text: &str) -> Vec<String> {
    let mut cleaned = String::new();
    let mut depth = 0;
    for ch in text.chars() {
        match ch {
            '[' | '(' | '{' | '<' => depth += 1,
            ']' | ')' | '}' | '>' => depth = (depth - 1).max(0),
            _ if depth == 0 => cleaned.push(ch),
            _ => {}
        }
    }
    cleaned
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .map(|w| w.trim_matches('\'').to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

fn cache_file(state: &AppState, video: &Path, model: &Path, translate: bool) -> anyhow::Result<PathBuf> {
    let meta = std::fs::metadata(video)?;
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
    let key = format!("{}|{}|{mtime}|{}|{translate}", video.display(), meta.len(), model.display());
    let hash = hex::encode(Sha1::digest(key.as_bytes()));
    Ok(state.config.data_dir.join("cache").join("transcripts").join(format!("{hash}.json")))
}

/// What's said in the video, word by word. `translate`: into English.
pub async fn transcript(state: &AppState, v: &Video, language: Option<&str>, translate: bool) -> anyhow::Result<Vec<Word>> {
    let model = model(state).ok_or_else(|| anyhow::anyhow!("no Whisper model (Settings › Subtitles)"))?;
    let cache = cache_file(state, Path::new(&v.path), &model, translate)?;
    if let Ok(body) = tokio::fs::read(&cache).await
        && let Ok(w) = serde_json::from_slice::<Vec<Word>>(&body)
    {
        return Ok(w);
    }
    let _one = ONE.lock().await;
    let tmp = tempfile::Builder::new().prefix("whisper-").tempdir_in(&state.config.data_dir)?;
    let wav = tmp.path().join("audio.wav");
    let ffmpeg = std::env::var("MATINEE_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let status = tokio::process::Command::new(ffmpeg)
        .args(["-nostdin", "-v", "error", "-y", "-i", &v.path, "-map", "0:a:0", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
        .arg(&wav)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .status()
        .await?;
    if !status.success() {
        anyhow::bail!("couldn't read the video's audio");
    }
    let out = tmp.path().join("words");
    let lang = language.map(|l| super::files::lang2(l)).filter(|l| l.len() == 2).unwrap_or_else(|| "auto".into());
    let mut cmd = tokio::process::Command::new(whisper_cli());
    cmd.arg("-m").arg(&model).arg("-f").arg(&wav).args(["-l", &lang, "-ml", "1", "-sow", "-oj", "-np", "-t", "8"]);
    // Exact word times need the model's size name (ggml-small.bin → small).
    if let Some(size) = model.file_stem().and_then(|s| s.to_str()).and_then(|s| s.strip_prefix("ggml-")).map(|s| s.trim_end_matches(".en").to_owned())
        && ["tiny", "base", "small", "medium"].contains(&size.as_str())
    {
        let name = if model.to_string_lossy().contains(".en") { format!("{size}.en") } else { size };
        cmd.args(["-dtw", &name]);
    }
    if translate {
        cmd.arg("-tr");
    }
    cmd.arg("-of").arg(&out).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
    let res = cmd.output().await?;
    if !res.status.success() {
        let err = String::from_utf8_lossy(&res.stderr);
        anyhow::bail!("Whisper failed: {}", err.lines().last().unwrap_or("").trim());
    }
    let json: serde_json::Value = serde_json::from_slice(&tokio::fs::read(out.with_extension("json")).await?)?;
    let list: Vec<Word> = json
        .get("transcription")
        .and_then(|t| t.as_array())
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let text = s.get("text")?.as_str()?.trim().to_owned();
            let from = s.pointer("/offsets/from")?.as_i64()?;
            let to = s.pointer("/offsets/to")?.as_i64()?;
            (!text.is_empty() && text != "-").then_some(Word { word: text, start_ms: from, end_ms: to })
        })
        .collect();
    if list.is_empty() {
        anyhow::bail!("Whisper heard nothing");
    }
    tokio::fs::create_dir_all(cache.parent().unwrap()).await?;
    tokio::fs::write(&cache, serde_json::to_vec(&list)?).await?;
    Ok(list)
}

const SHINGLE: usize = 4;
const CHUNK: usize = 120;

/// The longest run of matching words, then recursively either side of it
/// (Python's difflib matching blocks, which duet uses): (a, b, size).
fn blocks(a: &[String], b: &[String], out: &mut Vec<(usize, usize, usize)>, ao: usize, bo: usize) {
    if a.is_empty() || b.is_empty() {
        return;
    }
    let mut best = (0, 0, 0);
    let mut prev = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        let mut cur = vec![0usize; b.len() + 1];
        for j in 1..=b.len() {
            if a[i - 1] == b[j - 1] {
                cur[j] = prev[j - 1] + 1;
                if cur[j] > best.2 {
                    best = (i - cur[j], j - cur[j], cur[j]);
                }
            }
        }
        prev = cur;
    }
    let (i, j, n) = best;
    if n == 0 {
        return;
    }
    blocks(&a[..i], &b[..j], out, ao, bo);
    out.push((ao + i, bo + j, n));
    blocks(&a[i + n..], &b[j + n..], out, ao + i + n, bo + j + n);
}

/// Subtitle word index → heard word index (duet's align()).
pub fn align_words(sub: &[String], heard: &[String]) -> HashMap<usize, usize> {
    let mut idx: HashMap<&[String], Vec<usize>> = HashMap::new();
    for i in 0..sub.len().saturating_sub(SHINGLE - 1) {
        idx.entry(&sub[i..i + SHINGLE]).or_default().push(i);
    }
    idx.retain(|_, v| v.len() <= 20);
    let mut mapping = HashMap::new();
    let mut near = 0usize;
    let mut start = 0;
    while start < heard.len() {
        let part = &heard[start..(start + CHUNK).min(heard.len())];
        // Where this stretch is in the subtitle, by phrase votes.
        let mut votes: HashMap<i64, usize> = HashMap::new();
        for j in 0..part.len().saturating_sub(SHINGLE - 1) {
            for p in idx.get(&part[j..j + SHINGLE]).into_iter().flatten() {
                *votes.entry((*p as i64 - j as i64).div_euclid(40)).or_default() += 1;
            }
        }
        let best = votes.values().copied().max().unwrap_or(0);
        if best >= 3 {
            let bucket = votes.iter().filter(|(_, v)| **v as f64 >= best as f64 * 0.7).map(|(b, _)| *b).min_by_key(|b| (b * 40 - near as i64).abs()).unwrap_or(0);
            let anchor = (bucket * 40).max(0) as usize;
            let lo = anchor.saturating_sub(80);
            let hi = (anchor + part.len() * 13 / 10 + 80).min(sub.len());
            if lo < hi {
                let mut bl = Vec::new();
                blocks(&sub[lo..hi], part, &mut bl, 0, 0);
                for (a, b, size) in bl {
                    // One- and two-word matches of common words are noise.
                    if size < 3 {
                        continue;
                    }
                    for k in 0..size {
                        mapping.entry(lo + a + k).or_insert(start + b + k);
                    }
                    near = lo + a + size;
                }
            }
        }
        start += CHUNK / 2;
    }
    mapping
}

/// How far each cue must move (ms) to match the words heard, or None when
/// too little of the subtitle was found in what's said.
pub fn deltas(cues: &[Cue], heard: &[Word]) -> Option<Vec<i64>> {
    // Every subtitle word with its cue and place in the cue.
    let mut sub = Vec::new();
    let mut at = Vec::new();
    for (ci, c) in cues.iter().enumerate() {
        let ws = words(&c.text);
        let n = ws.len();
        for (k, w) in ws.into_iter().enumerate() {
            sub.push(w);
            at.push((ci, k, n));
        }
    }
    let heard_words: Vec<String> = heard.iter().map(|w| words(&w.word).join(" ")).collect();
    let mapping = align_words(&sub, &heard_words);
    // Per line: (place of the word in the line, its move). A line starts with
    // its first word, so that one decides when it's matched; otherwise the
    // middle of the moves, with words assumed spread evenly over the line.
    let mut samples: Vec<Vec<(usize, i64)>> = vec![Vec::new(); cues.len()];
    for (si, hi) in mapping {
        let (ci, k, n) = at[si];
        let c = &cues[ci];
        let expected = c.start_ms + (c.end_ms - c.start_ms) * k as i64 / n.max(1) as i64;
        samples[ci].push((k, heard[hi].start_ms - expected));
    }
    let mut known: Vec<(usize, i64)> = Vec::new();
    for (ci, mut s) in samples.into_iter().enumerate() {
        if s.is_empty() {
            continue;
        }
        let d = match s.iter().find(|(k, _)| *k == 0) {
            Some((_, d)) => *d,
            None => {
                s.sort_by_key(|(_, d)| *d);
                s[s.len() / 2].1
            }
        };
        known.push((ci, d));
    }
    if known.len() < 10 || known.len() * 4 < cues.len() {
        return None;
    }
    // Word times wobble by a few hundred ms, and now and then a common phrase
    // matches the wrong place: each line takes the middle move of the 15
    // matched lines around it. Real jumps (an ad break cut differently) still
    // come through, a few lines later.
    let raw: Vec<i64> = known.iter().map(|(_, d)| *d).collect();
    for (i, k) in known.iter_mut().enumerate() {
        let mut w: Vec<i64> = raw[i.saturating_sub(7)..(i + 8).min(raw.len())].to_vec();
        w.sort();
        k.1 = w[w.len() / 2];
    }
    // Lines with no word found: between their neighbours' moves.
    let idx: Vec<usize> = known.iter().map(|(ci, _)| *ci).collect();
    let mut out = Vec::with_capacity(cues.len());
    for (ci, c) in cues.iter().enumerate() {
        let d = match idx.binary_search(&ci) {
            Ok(k) => known[k].1,
            Err(0) => known[0].1,
            Err(k) if k >= known.len() => known[known.len() - 1].1,
            Err(k) => {
                let ((pi, pd), (ni, nd)) = (known[k - 1], known[k]);
                let (ps, ns) = (cues[pi].start_ms, cues[ni].start_ms);
                if ns > ps { pd + (nd - pd) * (c.start_ms - ps).clamp(0, ns - ps) / (ns - ps) } else { pd }
            }
        };
        out.push(d);
    }
    Some(out)
}

/// Subtitles written from what's heard (when no one has made any): lines of
/// up to two rows of 42 characters, at most 6 seconds, split at pauses.
pub fn cues_from(heard: &[Word]) -> Vec<Cue> {
    let mut out = Vec::new();
    let mut cur: Vec<&Word> = Vec::new();
    let flush = |cur: &mut Vec<&Word>, out: &mut Vec<Cue>| {
        if cur.is_empty() {
            return;
        }
        let text: String = cur.iter().map(|w| w.word.as_str()).collect::<Vec<_>>().join(" ");
        let text = if text.len() > 42 {
            // Two rows, broken at the space nearest the middle.
            let mid = text.len() / 2;
            match (text[..mid].rfind(' '), text[mid..].find(' ').map(|i| i + mid)) {
                (Some(a), Some(b)) => {
                    let cut = if mid - a <= b - mid { a } else { b };
                    format!("{}\n{}", &text[..cut], &text[cut + 1..])
                }
                (Some(a), None) | (None, Some(a)) => format!("{}\n{}", &text[..a], &text[a + 1..]),
                _ => text,
            }
        } else {
            text
        };
        out.push(Cue { start_ms: cur[0].start_ms, end_ms: cur[cur.len() - 1].end_ms.max(cur[0].start_ms + 700), text });
        cur.clear();
    };
    for w in heard {
        if let Some(last) = cur.last() {
            let len: usize = cur.iter().map(|w| w.word.len() + 1).sum::<usize>() + w.word.len();
            let pause = w.start_ms - last.end_ms > 700;
            let sentence_end = last.word.ends_with(['.', '?', '!']);
            if pause || sentence_end || len > 84 || w.end_ms - cur[0].start_ms > 6000 {
                flush(&mut cur, &mut out);
            }
        }
        cur.push(w);
    }
    flush(&mut cur, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard_from(text: &str, start: i64, step: i64) -> Vec<Word> {
        text.split(' ').enumerate().map(|(i, w)| Word { word: w.into(), start_ms: start + i as i64 * step, end_ms: start + i as i64 * step + step - 50 }).collect()
    }

    #[test]
    fn matches_lines_to_words_heard() {
        // 30 lines, each 6 words; speech has an intro the subtitle lacks, and the
        // subtitle runs 3 s early in its first half and 8 s early in its second
        // (an ad break cut differently).
        let line = |i: usize| format!("line number {i} says something rather {}", ["plain", "odd", "new", "dull", "wise"][i % 5]);
        let mut cues = Vec::new();
        let mut spoken = String::from("previously on the show a lot happened");
        for i in 0..30 {
            let real = 10_000 + i as i64 * 4000 + if i >= 15 { 20_000 } else { 0 };
            let shown = real - if i >= 15 { 8000 } else { 3000 };
            cues.push(Cue { start_ms: shown, end_ms: shown + 3000, text: format!("[MUSIC] {}", line(i)) });
            spoken.push(' ');
            spoken.push_str(&line(i));
        }
        // Lay the spoken words out at the real times.
        let mut heard = heard_from("previously on the show a lot happened", 0, 500);
        for i in 0..30 {
            let real = 10_000 + i as i64 * 4000 + if i >= 15 { 20_000 } else { 0 };
            heard.extend(heard_from(&line(i), real, 500));
        }
        let d = deltas(&cues, &heard).expect("aligned");
        assert!(d[..15].iter().all(|d| (*d - 3000).abs() <= 10), "{:?}", &d[..15]);
        assert!(d[15..].iter().all(|d| (*d - 8000).abs() <= 10), "{:?}", &d[15..]);
        // Nothing in common: no answer (falls back to the other ways).
        assert!(deltas(&cues, &heard_from("completely different words entirely here and there", 0, 500)).is_none());
    }

    #[test]
    fn writes_cues_from_words() {
        let heard = heard_from("Hello there. This is a fairly long sentence that keeps going on and on for a while.", 0, 300);
        let c = cues_from(&heard);
        assert!(c.len() >= 2 && c[0].text.starts_with("Hello there."), "{c:?}");
        assert!(c.iter().all(|c| c.text.lines().all(|l| l.len() <= 48)));
    }

    /// By hand, on a real file: MATINEE_CHECK_SRT=subtitle.srt MATINEE_CHECK_JSON=whisper.json
    /// cargo test -p matinee-server --lib whisper::tests::real -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real() {
        let srt = std::fs::read_to_string(std::env::var("MATINEE_CHECK_SRT").unwrap()).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(std::env::var("MATINEE_CHECK_JSON").unwrap()).unwrap()).unwrap();
        let heard: Vec<Word> = json["transcription"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|s| {
                let t = s["text"].as_str()?.trim().to_owned();
                (!t.is_empty() && t != "-").then(|| Word { word: t, start_ms: s["offsets"]["from"].as_i64().unwrap(), end_ms: s["offsets"]["to"].as_i64().unwrap() })
            })
            .collect();
        let cues = crate::subtitles::text::parse_srt(&srt);
        let d = deltas(&cues, &heard).expect("aligned");
        let mut sorted = d.clone();
        sorted.sort();
        let pct = |p: usize| sorted[(sorted.len() - 1) * p / 100];
        println!("{} lines, {} words heard; moves (ms): 10%={} 50%={} 90%={} min={} max={}", cues.len(), heard.len(), pct(10), pct(50), pct(90), sorted[0], sorted[sorted.len() - 1]);
        if let Ok(out) = std::env::var("MATINEE_CHECK_OUT") {
            let moved: Vec<Cue> = cues.iter().zip(&d).map(|(c, d)| Cue { start_ms: c.start_ms + d, end_ms: c.end_ms + d, text: c.text.clone() }).collect();
            std::fs::write(out, crate::subtitles::text::write_srt(&moved)).unwrap();
        }
        for (c, d) in cues.iter().zip(&d).step_by(cues.len() / 12 + 1) {
            println!("{:>8} ms {:+6} | {}", c.start_ms, d, c.text.replace('\n', " / "));
        }
    }
}
