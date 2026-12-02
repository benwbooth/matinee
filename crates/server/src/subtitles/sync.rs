//! Lines a subtitle up with the video (Bazarr's automatic synchronization):
//! the reference is a text subtitle inside the file when there is one, else
//! the speech found in the audio (WebRTC's voice detector), and alass works out
//! how far each stretch of lines must move (it handles ads cut out and other
//! jumps, not just one constant offset).

use super::files::{Video, cues_of};
use super::text::{self, Cue};
use crate::AppState;
use alass_core::{TimePoint, TimeSpan};
use std::io::Read;
use std::process::{Command, Stdio};

fn ffmpeg() -> String {
    std::env::var("MATINEE_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

/// Speech in the audio as (start, end) in ms. Runs ffmpeg; blocking.
pub fn speech(video: &str) -> anyhow::Result<Vec<(i64, i64)>> {
    let mut child = Command::new(ffmpeg())
        .args(["-nostdin", "-v", "error", "-i", video, "-map", "0:a:0", "-ac", "1", "-ar", "8000", "-f", "s16le", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut out = child.stdout.take().ok_or_else(|| anyhow::anyhow!("no audio from ffmpeg"))?;
    let mut vad = webrtc_vad::Vad::new_with_rate_and_mode(webrtc_vad::SampleRate::Rate8kHz, webrtc_vad::VadMode::Aggressive);
    // 10 ms frames: 80 samples of 16 bits.
    let mut buf = [0u8; 160];
    let mut frame = [0i16; 80];
    let (mut spans, mut start, mut t) = (Vec::new(), None::<i64>, 0i64);
    loop {
        match out.read_exact(&mut buf) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        }
        for (i, s) in frame.iter_mut().enumerate() {
            *s = i16::from_le_bytes([buf[2 * i], buf[2 * i + 1]]);
        }
        let voice = vad.is_voice_segment(&frame).unwrap_or(false);
        match (voice, start) {
            (true, None) => start = Some(t),
            (false, Some(s)) => {
                spans.push((s, t));
                start = None;
            }
            _ => {}
        }
        t += 10;
    }
    if let Some(s) = start {
        spans.push((s, t));
    }
    let _ = child.wait();
    if spans.is_empty() {
        anyhow::bail!("no speech found in the audio");
    }
    Ok(spans)
}

/// An embedded text subtitle's cues, extracted with ffmpeg (blocking).
pub fn embedded_cues(video: &str, track: usize) -> anyhow::Result<Vec<Cue>> {
    let out = Command::new(ffmpeg()).args(["-nostdin", "-v", "error", "-i", video, "-map", &format!("0:s:{track}"), "-f", "srt", "-"]).stderr(Stdio::null()).output()?;
    if !out.status.success() {
        anyhow::bail!("couldn't read subtitle track {track}");
    }
    Ok(text::parse_srt(&String::from_utf8_lossy(&out.stdout)))
}

/// How far each cue must move (ms) to match the reference spans.
pub fn align(reference: &[(i64, i64)], cues: &[Cue]) -> Vec<i64> {
    let span = |a: i64, b: i64| TimeSpan::new_safe(TimePoint::from(a), TimePoint::from(b.max(a + 1)));
    let r: Vec<TimeSpan> = reference.iter().map(|(a, b)| span(*a, *b)).collect();
    let l: Vec<TimeSpan> = cues.iter().map(|c| span(c.start_ms, c.end_ms)).collect();
    let (deltas, _) = alass_core::align(&r, &l, 7.0, Some(1.0), alass_core::standard_scoring, alass_core::NoProgressHandler);
    deltas.into_iter().map(|d| d.as_i64()).collect()
}

/// Syncs a saved subtitle file in place. Returns what it did, in words.
pub async fn sync_file(state: &AppState, v: &Video, sub_id: i64) -> anyhow::Result<String> {
    let path: String = sqlx::query_scalar("SELECT path FROM subtitle_files WHERE id = ?").bind(sub_id).fetch_one(&state.db).await?;
    let body = tokio::fs::read_to_string(&path).await?;
    let ass = text::format_of(&body) == "ass";
    let cues = cues_of(&body);
    if cues.is_empty() {
        anyhow::bail!("the subtitle has no lines");
    }
    // A text track inside the file is the best reference.
    let use_embedded = state.settings.text("subtitles.sync_reference") != "audio";
    let track = if use_embedded {
        crate::stream::probe(state, v.file_id, &v.path).await.ok().and_then(|p| p.subs.iter().position(|(_, s)| !crate::stream::is_image_sub(&crate::stream::sv(s, "codec_name"))))
    } else {
        None
    };
    let video = v.path.clone();
    let cues2 = cues.clone();
    let (deltas, against) = tokio::task::spawn_blocking(move || -> anyhow::Result<(Vec<i64>, &'static str)> {
        let reference: Vec<(i64, i64)> = match track.map(|t| embedded_cues(&video, t)) {
            Some(Ok(r)) if r.len() > 20 => r.into_iter().map(|c| (c.start_ms, c.end_ms)).collect(),
            _ => return Ok((align(&speech(&video)?, &cues2), "the audio")),
        };
        Ok((align(&reference, &cues2), "the subtitle inside the file"))
    })
    .await??;
    let max = state.settings.number("subtitles.sync_max_offset") * 1000;
    let biggest = deltas.iter().map(|d| d.abs()).max().unwrap_or(0);
    if biggest > max {
        anyhow::bail!("it would move lines by {:.1} s, more than the {} s allowed", biggest as f64 / 1000.0, max / 1000);
    }
    let new = if ass {
        // ASS keeps its styling: one overall shift (the most common move).
        let mut counts = std::collections::HashMap::new();
        for d in &deltas {
            *counts.entry(*d).or_insert(0) += 1;
        }
        let common = counts.into_iter().max_by_key(|(_, n)| *n).map(|(d, _)| d).unwrap_or(0);
        text::shift(&body, common)
    } else {
        let moved: Vec<Cue> = cues.iter().zip(&deltas).map(|(c, d)| Cue { start_ms: c.start_ms + d, end_ms: c.end_ms + d, text: c.text.clone() }).collect();
        text::write_srt(&moved)
    };
    tokio::fs::write(&path, new).await?;
    sqlx::query("UPDATE subtitle_files SET synced = 1 WHERE id = ?").bind(sub_id).execute(&state.db).await?;
    let median = {
        let mut d = deltas.clone();
        d.sort();
        d.get(d.len() / 2).copied().unwrap_or(0)
    };
    Ok(format!("synced to {against} (moved {:+.1} s)", median as f64 / 1000.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_constant_offset() {
        // Speech every 3 s; the subtitle is 2.5 s late.
        let reference: Vec<(i64, i64)> = (0..40).map(|i| (i * 3000 + 200, i * 3000 + 1500 + (i % 3) * 200)).collect();
        let cues: Vec<Cue> = reference.iter().map(|(a, b)| Cue { start_ms: a + 2500, end_ms: b + 2500, text: "x".into() }).collect();
        let d = align(&reference, &cues);
        assert!(d.iter().all(|d| (*d + 2500).abs() <= 20), "{d:?}");
    }
}
