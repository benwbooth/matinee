//! Subtitles for files on the drive, Bazarr's way: work out which of the
//! wanted languages each video is missing (counting subtitles next to it and,
//! if allowed, inside it), search the providers, score with Bazarr's weights,
//! save the best next to the video, upgrade it for a while, and sync it to the
//! speech when the match isn't exact.

use super::score::{self, Matches};
use super::text::{self, Cue};
use crate::AppState;
use crate::events::EventInput;
use crate::indexers::release;
use chrono::{DateTime, TimeDelta, Utc};
use matinee_core::Level;
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const SUB_EXTS: [&str; 5] = ["srt", "ass", "ssa", "vtt", "sub"];

/// 3-letter → 2-letter codes (what file names use).
const LANGS: &[(&str, &str, &str)] = &[
    ("eng", "en", "english"),
    ("spa", "es", "spanish"),
    ("fre", "fr", "french"),
    ("fra", "fr", "french"),
    ("ger", "de", "german"),
    ("deu", "de", "german"),
    ("ita", "it", "italian"),
    ("por", "pt", "portuguese"),
    ("dut", "nl", "dutch"),
    ("nld", "nl", "dutch"),
    ("swe", "sv", "swedish"),
    ("dan", "da", "danish"),
    ("nor", "no", "norwegian"),
    ("fin", "fi", "finnish"),
    ("pol", "pl", "polish"),
    ("rus", "ru", "russian"),
    ("jpn", "ja", "japanese"),
    ("kor", "ko", "korean"),
    ("chi", "zh", "chinese"),
    ("zho", "zh", "chinese"),
    ("ara", "ar", "arabic"),
    ("heb", "he", "hebrew"),
    ("hin", "hi", "hindi"),
    ("tur", "tr", "turkish"),
    ("gre", "el", "greek"),
    ("ell", "el", "greek"),
    ("cze", "cs", "czech"),
    ("ces", "cs", "czech"),
    ("hun", "hu", "hungarian"),
    ("rum", "ro", "romanian"),
    ("ron", "ro", "romanian"),
    ("ukr", "uk", "ukrainian"),
    ("vie", "vi", "vietnamese"),
    ("tha", "th", "thai"),
    ("ind", "id", "indonesian"),
];

/// Any language spelling (en, eng, english) → the 3-letter code.
pub fn lang3(code: &str) -> Option<String> {
    let c = code.trim().to_lowercase();
    if c.is_empty() {
        return None;
    }
    LANGS.iter().find(|(a3, a2, name)| *a3 == c || *a2 == c || *name == c).map(|(a3, _, _)| match *a3 {
        "fra" => "fre".to_owned(),
        "deu" => "ger".to_owned(),
        "nld" => "dut".to_owned(),
        "zho" => "chi".to_owned(),
        "ell" => "gre".to_owned(),
        "ces" => "cze".to_owned(),
        "ron" => "rum".to_owned(),
        other => other.to_owned(),
    })
    .or_else(|| (c.len() == 3 && c.chars().all(|ch| ch.is_ascii_lowercase())).then_some(c))
}

pub fn lang2(code3: &str) -> String {
    LANGS.iter().find(|(a3, _, _)| *a3 == code3).map(|(_, a2, _)| (*a2).to_owned()).unwrap_or_else(|| code3.to_owned())
}

/// What a subtitle file next to a video says about itself in its name:
/// "Show - S01E01.en.hi.srt" → (eng, hi, not forced).
pub fn parse_sidecar(video: &Path, sub: &Path) -> Option<(String, bool, bool)> {
    let vstem = video.file_stem()?.to_str()?;
    let name = sub.file_name()?.to_str()?;
    let ext = sub.extension()?.to_str()?.to_lowercase();
    if !SUB_EXTS.contains(&ext.as_str()) || !name.starts_with(vstem) {
        return None;
    }
    let middle = &name[vstem.len()..name.len() - ext.len() - 1];
    let (mut lang, mut hi, mut forced) = (None, false, false);
    for part in middle.split(['.', '_', '-', ' ']).filter(|p| !p.is_empty()) {
        match part.to_lowercase().as_str() {
            "hi" | "sdh" | "cc" => hi = true,
            "forced" | "foreign" => forced = true,
            "default" => {}
            p => {
                if lang.is_none() {
                    lang = lang3(p).filter(|l| LANGS.iter().any(|(a3, _, _)| a3 == l) || p.len() == 3);
                }
            }
        }
    }
    // No language in the name: Jellyfin and Bazarr treat it as unknown.
    Some((lang.unwrap_or_else(|| "und".into()), hi, forced))
}

/// The name Matinee saves a subtitle under (Bazarr's naming).
pub fn sidecar_name(video: &Path, lang3: &str, hi: bool, forced: bool, ext: &str) -> PathBuf {
    let stem = video.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut name = format!("{stem}.{}", lang2(lang3));
    if hi {
        name.push_str(".hi");
    }
    if forced {
        name.push_str(".forced");
    }
    name.push('.');
    name.push_str(ext);
    video.with_file_name(name)
}

// ---- What's there and what's missing -------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct Have {
    pub language: String,
    pub hi: bool,
    pub forced: bool,
    /// A track inside the video (not a file next to it).
    pub embedded: bool,
    pub image: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Profile {
    pub languages: Vec<String>,
    /// either, required or never
    pub hearing_impaired: String,
    /// off, also or only
    pub forced: String,
    /// text, any or none
    pub embedded: String,
    pub skip_audio: bool,
}

impl Profile {
    pub fn from(state: &AppState) -> Profile {
        let s = &state.settings;
        Profile {
            languages: s.list("subtitles.languages").iter().filter_map(|l| lang3(l)).collect(),
            hearing_impaired: s.text("subtitles.hearing_impaired"),
            forced: s.text("subtitles.forced"),
            embedded: s.text("subtitles.embedded"),
            skip_audio: s.bool("subtitles.skip_audio"),
        }
    }

    fn hi_ok(&self, hi: bool) -> bool {
        match self.hearing_impaired.as_str() {
            "required" => hi,
            "never" => !hi,
            _ => true,
        }
    }

    /// (language, forced) pairs wanted.
    pub fn wanted(&self) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        for l in &self.languages {
            if self.forced != "only" {
                out.push((l.clone(), false));
            }
            if self.forced != "off" {
                out.push((l.clone(), true));
            }
        }
        out
    }

    /// Which wanted (language, forced) a video is missing.
    pub fn missing(&self, have: &[Have], audio: &[String]) -> Vec<(String, bool)> {
        self.wanted()
            .into_iter()
            .filter(|(lang, forced)| !(self.skip_audio && !forced && audio.iter().any(|a| a == lang)))
            .filter(|(lang, forced)| {
                !have.iter().any(|h| {
                    h.language == *lang
                        && h.forced == *forced
                        && self.hi_ok(h.hi)
                        && (!h.embedded || match self.embedded.as_str() {
                            "any" => true,
                            "text" => !h.image,
                            _ => false,
                        })
                })
            })
            .collect()
    }
}

/// A video on the drive with what's known about it.
#[derive(Debug, Clone, Default)]
pub struct Video {
    pub file_id: i64,
    pub title_id: i64,
    pub kind: String,
    pub title: String,
    pub label: String,
    pub path: String,
    pub size: i64,
    pub episode: Option<(i64, i64)>,
    pub imdb: Option<String>,
    /// The release name it came from (or the file name).
    pub release: String,
    pub group: String,
}

impl Video {
    pub fn parsed(&self) -> release::Parsed {
        let mut p = release::parse(&self.release);
        if p.group.is_empty() {
            p.group = self.group.clone();
        }
        if p.episodes.is_empty()
            && let Some((s, e)) = self.episode
        {
            p.season = Some(s);
            p.episodes = vec![e];
        }
        p
    }
}

pub async fn videos(state: &AppState, only: Option<i64>) -> anyhow::Result<Vec<Video>> {
    let rows = sqlx::query(&format!(
        "SELECT f.id, f.title_id, f.path, f.size, f.release_group, t.kind, t.title, e.season, e.number, e.name,
                (SELECT value FROM external_ids x WHERE x.title_id = t.id AND x.kind = 'imdb' LIMIT 1) AS imdb,
                (SELECT release FROM file_downloads d WHERE d.path = f.path AND d.release != '' LIMIT 1) AS release
         FROM media_files f JOIN titles t ON t.id = f.title_id LEFT JOIN episodes e ON e.id = f.episode_id
         WHERE f.present = 1 AND t.kind IN ('movie', 'series') {} ORDER BY t.sort_title, e.season, e.number",
        if only.is_some() { "AND f.id = ?" } else { "" }
    ))
    .bind(only)
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let path: String = r.get("path");
            let episode = match (r.get::<Option<i64>, _>("season"), r.get::<Option<i64>, _>("number")) {
                (Some(s), Some(n)) => Some((s, n)),
                _ => None,
            };
            let file = Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            Video {
                file_id: r.get("id"),
                title_id: r.get("title_id"),
                kind: r.get("kind"),
                title: r.get("title"),
                label: episode.map(|(s, n)| format!("S{s:02}E{n:02}")).unwrap_or_default(),
                path,
                size: r.get("size"),
                episode,
                imdb: r.get("imdb"),
                release: r.get::<Option<String>, _>("release").unwrap_or(file),
                group: r.get("release_group"),
            }
        })
        .collect())
}

/// The subtitle tracks inside a video, and its audio languages (probes it once).
async fn embedded(state: &AppState, v: &Video) -> (Vec<Have>, Vec<String>) {
    let Ok(p) = crate::stream::probe(state, v.file_id, &v.path).await else { return (Vec::new(), Vec::new()) };
    let unknown = lang3(&state.settings.text("subtitles.unknown_language"));
    let subs = p
        .subs
        .iter()
        .filter_map(|(_, s)| {
            let tag = crate::stream::tag(s, "language");
            let lang = lang3(&tag).filter(|l| l != "und").or_else(|| unknown.clone())?;
            let title = crate::stream::tag(s, "title").to_lowercase();
            Some(Have {
                language: lang,
                hi: crate::stream::disposition(s, "hearing_impaired") || title.contains("sdh"),
                forced: crate::stream::disposition(s, "forced") || title.contains("forced"),
                embedded: true,
                image: crate::stream::is_image_sub(&crate::stream::sv(s, "codec_name")),
            })
        })
        .collect();
    let audio = p.audio.iter().filter_map(|(_, a)| lang3(&crate::stream::tag(a, "language"))).collect();
    (subs, audio)
}

/// Finds subtitle files next to a video and records them; forgets vanished ones.
pub async fn index_one(state: &AppState, v: &Video) -> anyhow::Result<Vec<Have>> {
    let video = Path::new(&v.path);
    let mut found = HashSet::new();
    if let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str())) {
        let mut rd = match tokio::fs::read_dir(dir).await {
            Ok(rd) => Some(rd),
            Err(_) => None,
        };
        while let Some(rd2) = rd.as_mut() {
            let Ok(Some(e)) = rd2.next_entry().await else { break };
            let p = e.path();
            if !p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(stem)) {
                continue;
            }
            let Some((lang, hi, forced)) = parse_sidecar(video, &p) else { continue };
            let ps = p.to_string_lossy().into_owned();
            found.insert(ps.clone());
            sqlx::query("INSERT INTO subtitle_files (media_file_id, path, language, hi, forced, added_at) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (path) DO UPDATE SET media_file_id = excluded.media_file_id")
                .bind(v.file_id)
                .bind(&ps)
                .bind(&lang)
                .bind(hi)
                .bind(forced)
                .bind(Utc::now().to_rfc3339())
                .execute(&state.db)
                .await?;
        }
    }
    let known: Vec<(i64, String, String, bool, bool)> = sqlx::query_as("SELECT id, path, language, hi, forced FROM subtitle_files WHERE media_file_id = ?").bind(v.file_id).fetch_all(&state.db).await?;
    let mut have = Vec::new();
    for (id, p, lang, hi, forced) in known {
        if !found.contains(&p) {
            sqlx::query("DELETE FROM subtitle_files WHERE id = ?").bind(id).execute(&state.db).await?;
            continue;
        }
        have.push(Have { language: lang, hi, forced, embedded: false, image: false });
    }
    Ok(have)
}

// ---- Providers -----------------------------------------------------------------

/// A subtitle a provider offers.
#[derive(Debug, Clone, Default)]
pub struct Offer {
    pub provider: String,
    pub id: String,
    pub language: String,
    pub release: String,
    pub hi: bool,
    pub forced: bool,
    pub hash: bool,
    /// Where to get it (a link, or OpenSubtitles.com's file id).
    pub link: String,
    pub uploader: String,
    pub matches: Matches,
    pub score: i64,
}

fn addon_name(base: &str) -> String {
    let host = base.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or(base);
    if host.contains("opensubtitles") { "opensubtitles".into() } else { host.to_owned() }
}

/// A Stremio subtitles add-on (OpenSubtitles v3 by default).
async fn search_addon(state: &AppState, base: &str, v: &Video, hash: Option<&(String, u64)>, langs: &[String]) -> anyhow::Result<Vec<Offer>> {
    let Some(imdb) = &v.imdb else { return Ok(Vec::new()) };
    let (kind, id) = match v.episode {
        Some((s, e)) => ("series", format!("{imdb}:{s}:{e}")),
        None => ("movie", imdb.clone()),
    };
    let mut extra = Vec::new();
    if let Some((h, size)) = hash {
        extra.push(format!("videoHash={h}"));
        extra.push(format!("videoSize={size}"));
    }
    let fname = Path::new(&v.path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    extra.push(format!("filename={}", url::form_urlencoded::byte_serialize(fname.as_bytes()).collect::<String>()));
    let url = format!("{}/subtitles/{kind}/{id}/{}.json", base.trim_end_matches('/'), extra.join("&"));
    let reply: Value = super::http(state)?.get(&url).send().await?.error_for_status()?.json().await?;
    let name = addon_name(base);
    Ok(reply
        .get("subtitles")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let get = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            let lang = lang3(&get("lang"))?;
            let link = get("url");
            if !langs.contains(&lang) || !link.starts_with("http") || get("id").is_empty() {
                return None;
            }
            let release = get("movieReleaseName");
            let low = release.to_lowercase();
            Some(Offer {
                provider: name.clone(),
                id: get("id"),
                language: lang,
                hi: low.contains("sdh") || low.contains(".hi.") || low.contains("hearing"),
                forced: low.contains("forced"),
                hash: get("m") == "h",
                release,
                link,
                ..Default::default()
            })
        })
        .collect())
}

const OS_API: &str = "https://api.opensubtitles.com/api/v1";

fn os_headers(state: &AppState, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    rb.header("Api-Key", state.settings.text("subtitles.opensubtitles_key")).header("User-Agent", "Matinee v0.1").header("Accept", "application/json")
}

/// OpenSubtitles.com's own API (needs a free API key).
async fn search_opensubtitles(state: &AppState, v: &Video, hash: Option<&(String, u64)>, langs: &[String]) -> anyhow::Result<Vec<Offer>> {
    let Some(imdb) = v.imdb.as_deref().map(|i| i.trim_start_matches("tt").trim_start_matches('0').to_owned()) else { return Ok(Vec::new()) };
    let languages: Vec<String> = langs.iter().map(|l| lang2(l)).collect();
    let mut q: Vec<(String, String)> = vec![("languages".into(), languages.join(","))];
    match v.episode {
        Some((s, e)) => {
            q.push(("parent_imdb_id".into(), imdb));
            q.push(("season_number".into(), s.to_string()));
            q.push(("episode_number".into(), e.to_string()));
        }
        None => q.push(("imdb_id".into(), imdb)),
    }
    if let Some((h, _)) = hash {
        q.push(("moviehash".into(), h.clone()));
    }
    let machine = state.settings.bool("subtitles.machine_translated");
    let reply: Value = os_headers(state, super::http(state)?.get(format!("{OS_API}/subtitles")).query(&q)).send().await?.error_for_status()?.json().await?;
    Ok(reply
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let a = d.get("attributes")?;
            let b = |k: &str| a.get(k).and_then(Value::as_bool).unwrap_or(false);
            if !machine && (b("machine_translated") || b("ai_translated")) {
                return None;
            }
            let file = a.pointer("/files/0/file_id")?.as_i64()?;
            Some(Offer {
                provider: "opensubtitles.com".into(),
                id: file.to_string(),
                language: lang3(a.get("language").and_then(Value::as_str).unwrap_or_default())?,
                release: a.get("release").and_then(Value::as_str).unwrap_or_default().to_owned(),
                hi: b("hearing_impaired"),
                forced: b("foreign_parts_only"),
                hash: b("moviehash_match"),
                link: file.to_string(),
                uploader: a.pointer("/uploader/name").and_then(Value::as_str).unwrap_or_default().to_owned(),
                ..Default::default()
            })
        })
        .collect())
}

static OS_TOKEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

async fn fetch_opensubtitles(state: &AppState, file_id: &str) -> anyhow::Result<Vec<u8>> {
    let http = super::http(state)?;
    let user = state.settings.text("subtitles.opensubtitles_username");
    if !user.is_empty() && OS_TOKEN.lock().unwrap().is_none() {
        let r: Value = os_headers(state, http.post(format!("{OS_API}/login")))
            .json(&json!({ "username": user, "password": state.settings.text("subtitles.opensubtitles_password") }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        *OS_TOKEN.lock().unwrap() = r.get("token").and_then(Value::as_str).map(str::to_owned);
    }
    let mut rb = os_headers(state, http.post(format!("{OS_API}/download"))).json(&json!({ "file_id": file_id.parse::<i64>().unwrap_or(0) }));
    if let Some(t) = OS_TOKEN.lock().unwrap().clone() {
        rb = rb.bearer_auth(t);
    }
    let r: Value = rb.send().await?.error_for_status()?.json().await?;
    let link = r.get("link").and_then(Value::as_str).ok_or_else(|| anyhow::anyhow!("OpenSubtitles.com gave no download link ({})", r.get("message").and_then(Value::as_str).unwrap_or("quota?")))?;
    Ok(http.get(link).send().await?.error_for_status()?.bytes().await?.to_vec())
}

async fn fetch(state: &AppState, o: &Offer) -> anyhow::Result<Vec<u8>> {
    if o.provider == "opensubtitles.com" {
        return fetch_opensubtitles(state, &o.link).await;
    }
    let bytes = super::http(state)?.get(&o.link).send().await?.error_for_status()?.bytes().await?.to_vec();
    // Some sources send gzip without saying so.
    if bytes.starts_with(&[0x1f, 0x8b]) {
        use std::io::Read;
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&bytes[..]).read_to_end(&mut out)?;
        return Ok(out);
    }
    Ok(bytes)
}

/// Every provider's offers for a video, scored and best first (blacklist and
/// the hearing-impaired/forced rules applied; nothing below `min` unless `all`).
pub async fn search(state: &AppState, v: &Video, langs: &[String], all: bool) -> anyhow::Result<Vec<Offer>> {
    let hash = super::hash_local(&v.path).await.ok();
    let mut jobs = Vec::new();
    for base in state.settings.list("subtitles.addons") {
        let (state, v, hash, langs) = (state.clone(), v.clone(), hash.clone(), langs.to_vec());
        jobs.push(tokio::spawn(async move { search_addon(&state, &base, &v, hash.as_ref(), &langs).await.map_err(|e| format!("{}: {e:#}", addon_name(&base))) }));
    }
    if !state.settings.text("subtitles.opensubtitles_key").is_empty() {
        let (state, v, hash, langs) = (state.clone(), v.clone(), hash.clone(), langs.to_vec());
        jobs.push(tokio::spawn(async move { search_opensubtitles(&state, &v, hash.as_ref(), &langs).await.map_err(|e| format!("OpenSubtitles.com: {e:#}")) }));
    }
    let mut offers = Vec::new();
    let mut errors = Vec::new();
    for j in jobs {
        match j.await {
            Ok(Ok(o)) => offers.extend(o),
            Ok(Err(e)) => errors.push(e),
            Err(e) => errors.push(e.to_string()),
        }
    }
    if offers.is_empty() && !errors.is_empty() {
        anyhow::bail!("{}", errors.join("; "));
    }
    let blocked: HashSet<(String, String)> = sqlx::query_as("SELECT provider, provider_id FROM subtitle_blacklist").fetch_all(&state.db).await?.into_iter().collect();
    let profile = Profile::from(state);
    let parsed = v.parsed();
    let episode = v.episode.is_some();
    let min = state.settings.number(if episode { "subtitles.min_score_episodes" } else { "subtitles.min_score_movies" });
    let want_hi = profile.hearing_impaired == "required";
    let mut out: Vec<Offer> = offers
        .into_iter()
        .filter(|o| !blocked.contains(&(o.provider.clone(), o.id.clone())))
        .filter(|o| all || profile.hi_ok(o.hi))
        .map(|mut o| {
            o.matches = score::matches(&parsed, &o.release, o.hash, true, want_hi, o.hi);
            o.score = score::percent(&o.matches, episode);
            o
        })
        .filter(|o| all || o.score >= min)
        .collect();
    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| score::points(&b.matches, episode).cmp(&score::points(&a.matches, episode))));
    let mut seen = HashSet::new();
    out.retain(|o| seen.insert((o.provider.clone(), o.id.clone())));
    Ok(out)
}

// ---- Saving ----------------------------------------------------------------------

fn clean(state: &AppState, raw: &[u8]) -> (String, &'static str) {
    let t = text::decode(raw);
    match text::format_of(&t) {
        "ass" => (t, "ass"),
        _ => {
            let mut cues = text::parse_srt(&t);
            if state.settings.bool("subtitles.common_fixes") {
                cues = text::common_fixes(cues);
            }
            if state.settings.bool("subtitles.remove_hi") {
                cues = text::remove_hi(cues);
            }
            (text::write_srt(&cues), "srt")
        }
    }
}

/// Downloads an offer, tidies it, saves it next to the video (replacing an
/// older Matinee copy of the same language), and syncs it when needed.
pub async fn save(state: &AppState, v: &Video, o: &Offer, forced: bool, manual: bool) -> anyhow::Result<i64> {
    let raw = fetch(state, o).await?;
    let (body, ext) = clean(state, &raw);
    store(state, v, o, body, ext, forced, manual).await
}

/// Subtitles Whisper writes from what's said (nobody has made any yet).
/// `translate`: the speech is in another language; these are in English.
pub async fn write_from_speech(state: &AppState, v: &Video, lang: &str, audio_lang: Option<&str>) -> anyhow::Result<i64> {
    let translate = audio_lang != Some(lang);
    let heard = super::whisper::transcript(state, v, audio_lang, translate).await?;
    let cues = super::whisper::cues_from(&heard);
    if cues.len() < 10 {
        anyhow::bail!("Whisper heard too little to make subtitles");
    }
    let o = Offer {
        provider: "whisper".into(),
        id: String::new(),
        language: lang.to_owned(),
        release: if translate { "Written by Whisper (translated)".into() } else { "Written by Whisper".into() },
        // Made from this very file's audio: no sync needed.
        hash: true,
        score: 0,
        ..Default::default()
    };
    store(state, v, &o, super::text::write_srt(&cues), "srt", false, false).await
}

async fn store(state: &AppState, v: &Video, o: &Offer, body: String, ext: &'static str, forced: bool, manual: bool) -> anyhow::Result<i64> {
    if body.trim().is_empty() {
        anyhow::bail!("the subtitle from {} was empty", o.provider);
    }
    let video = Path::new(&v.path);
    let hi = o.hi;
    let dest = sidecar_name(video, &o.language, hi, forced, ext);
    // Matinee's older subtitle in this language goes (an upgrade); a person's own files stay.
    let old: Vec<(i64, String)> = sqlx::query_as("SELECT id, path FROM subtitle_files WHERE media_file_id = ? AND language = ? AND forced = ? AND provider != 'disk'")
        .bind(v.file_id)
        .bind(&o.language)
        .bind(forced)
        .fetch_all(&state.db)
        .await?;
    let upgrade = !old.is_empty();
    for (id, p) in old {
        if p != dest.to_string_lossy() {
            let _ = tokio::fs::remove_file(&p).await;
        }
        sqlx::query("DELETE FROM subtitle_files WHERE id = ?").bind(id).execute(&state.db).await?;
    }
    let tmp = dest.with_extension(format!("{ext}.part"));
    tokio::fs::write(&tmp, body.as_bytes()).await?;
    tokio::fs::rename(&tmp, &dest).await?;
    let ps = dest.to_string_lossy().into_owned();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO subtitle_files (media_file_id, path, language, hi, forced, provider, provider_id, score, release, manual, added_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (path) DO UPDATE SET language = excluded.language, hi = excluded.hi, forced = excluded.forced, provider = excluded.provider, provider_id = excluded.provider_id,
            score = excluded.score, release = excluded.release, manual = excluded.manual, synced = 0, added_at = excluded.added_at RETURNING id",
    )
    .bind(v.file_id)
    .bind(&ps)
    .bind(&o.language)
    .bind(hi)
    .bind(forced)
    .bind(&o.provider)
    .bind(&o.id)
    .bind(o.score)
    .bind(&o.release)
    .bind(manual)
    .bind(Utc::now().to_rfc3339())
    .fetch_one(&state.db)
    .await?;
    sqlx::query("DELETE FROM subtitle_searches WHERE media_file_id = ? AND language = ? AND forced = ?").bind(v.file_id).bind(&o.language).bind(forced).execute(&state.db).await?;
    // Not made from this file and not a close match: line it up with the speech.
    let episode = v.episode.is_some();
    let below = state.settings.number(if episode { "subtitles.sync_below_episodes" } else { "subtitles.sync_below_movies" });
    let mut synced = String::new();
    if state.settings.bool("subtitles.sync") && !o.hash && o.score < below && !forced {
        match super::sync::sync_file(state, v, id).await {
            Ok(m) => synced = format!("; {m}"),
            Err(e) => synced = format!("; not synced: {e:#}"),
        }
    }
    let what = if v.label.is_empty() { v.title.clone() } else { format!("{} {}", v.title, v.label) };
    let verb = if upgrade { "Upgraded" } else { "Downloaded" };
    state
        .events
        .emit(
            EventInput::new(if upgrade { "subtitles.upgraded" } else { "subtitles.downloaded" }, Level::Info, "subtitles", format!("{verb} {} subtitles for {what} from {} ({}%){synced}", super::language_name(&o.language), o.provider, o.score))
                .data(json!({ "file_id": v.file_id, "title_id": v.title_id, "subtitle_id": id, "provider": o.provider, "score": o.score, "manual": manual, "language": o.language })),
        )
        .await;
    Ok(id)
}

// ---- The pass --------------------------------------------------------------------

fn due(attempts: i64, last: &str, now: DateTime<Utc>, every: TimeDelta) -> bool {
    let Ok(last) = DateTime::parse_from_rfc3339(last) else { return true };
    // Bazarr's adaptive searching: every pass at first, then daily, then weekly.
    let wait = if attempts < 3 { every } else if attempts < 8 { TimeDelta::days(1).max(every) } else { TimeDelta::days(7) };
    now - last.with_timezone(&Utc) >= wait - TimeDelta::minutes(5)
}

/// What a video has and is missing (indexes the drive and probes it first).
pub async fn state_of(state: &AppState, v: &Video, profile: &Profile) -> anyhow::Result<(Vec<Have>, Vec<(String, bool)>)> {
    let mut have = index_one(state, v).await?;
    let (inside, audio) = embedded(state, v).await;
    have.extend(inside);
    let missing = profile.missing(&have, &audio);
    Ok((have, missing))
}

/// Searches for one video's missing languages; returns how many were saved.
pub async fn fill(state: &AppState, v: &Video, missing: &[(String, bool)]) -> anyhow::Result<usize> {
    if missing.is_empty() {
        return Ok(0);
    }
    let langs: Vec<String> = missing.iter().map(|(l, _)| l.clone()).collect::<HashSet<_>>().into_iter().collect();
    let offers = search(state, v, &langs, false).await;
    let now = Utc::now().to_rfc3339();
    for (l, f) in missing {
        sqlx::query("INSERT INTO subtitle_searches (media_file_id, language, forced, attempts, last_at) VALUES (?, ?, ?, 1, ?) ON CONFLICT DO UPDATE SET attempts = attempts + 1, last_at = excluded.last_at")
            .bind(v.file_id)
            .bind(l)
            .bind(f)
            .bind(&now)
            .execute(&state.db)
            .await?;
    }
    let offers = offers?;
    let mut saved = 0;
    for (lang, forced) in missing {
        let pick = offers.iter().find(|o| &o.language == lang && o.forced == *forced);
        if let Some(o) = pick {
            match save(state, v, o, *forced, false).await {
                Ok(_) => saved += 1,
                Err(e) => tracing::warn!("subtitles for {}: {e:#}", v.path),
            }
            continue;
        }
        // Nothing good enough after a few tries: Whisper writes them, in the
        // spoken language or in English (translated).
        if *forced || !state.settings.bool("subtitles.whisper_fallback") || super::whisper::model(state).is_none() {
            continue;
        }
        let attempts: i64 = sqlx::query_scalar("SELECT attempts FROM subtitle_searches WHERE media_file_id = ? AND language = ? AND forced = 0").bind(v.file_id).bind(lang).fetch_optional(&state.db).await?.unwrap_or(0);
        if attempts < 3 {
            continue;
        }
        let audio = crate::stream::probe(state, v.file_id, &v.path).await.ok().and_then(|p| p.audio.first().and_then(|(_, a)| lang3(&crate::stream::tag(a, "language"))));
        if audio.as_deref() != Some(lang.as_str()) && lang != "eng" {
            continue;
        }
        match write_from_speech(state, v, lang, audio.as_deref()).await {
            Ok(_) => saved += 1,
            Err(e) => tracing::info!("Whisper subtitles for {}: {e:#}", v.path),
        }
    }
    Ok(saved)
}

/// Better subtitles for recent downloads that weren't a perfect match.
async fn upgrades(state: &AppState, budget: &mut i64) -> anyhow::Result<usize> {
    if !state.settings.bool("subtitles.upgrade") {
        return Ok(0);
    }
    let since = (Utc::now() - TimeDelta::days(state.settings.number("subtitles.upgrade_days"))).to_rfc3339();
    let manual = state.settings.bool("subtitles.upgrade_manual");
    let rows: Vec<(i64, String, bool, i64, String)> = sqlx::query_as(&format!(
        "SELECT media_file_id, language, forced, COALESCE(score, 0), provider FROM subtitle_files WHERE provider NOT IN ('disk', 'extracted', 'upload') AND COALESCE(score, 0) < 100 AND (added_at >= ? OR provider = 'whisper') {}",
        if manual { "" } else { "AND manual = 0" }
    ))
    .bind(&since)
    .fetch_all(&state.db)
    .await?;
    let mut n = 0;
    let every = TimeDelta::hours(state.settings.number("subtitles.every_hours").max(1));
    let now = Utc::now();
    for (file, lang, forced, score, provider) in rows {
        if *budget <= 0 {
            break;
        }
        // Whisper's stand-ins are looked past for good, so gently (as for missing ones).
        if provider == "whisper" {
            let last: Option<(i64, String)> = sqlx::query_as("SELECT attempts, last_at FROM subtitle_searches WHERE media_file_id = ? AND language = ? AND forced = ?").bind(file).bind(&lang).bind(forced).fetch_optional(&state.db).await?;
            if last.as_ref().is_some_and(|(a, t)| !due(*a, t, now, every)) {
                continue;
            }
            sqlx::query("INSERT INTO subtitle_searches (media_file_id, language, forced, attempts, last_at) VALUES (?, ?, ?, 1, ?) ON CONFLICT DO UPDATE SET attempts = attempts + 1, last_at = excluded.last_at")
                .bind(file)
                .bind(&lang)
                .bind(forced)
                .bind(now.to_rfc3339())
                .execute(&state.db)
                .await?;
        }
        let Some(v) = videos(state, Some(file)).await?.into_iter().next() else { continue };
        *budget -= 1;
        let Ok(offers) = search(state, &v, std::slice::from_ref(&lang), false).await else { continue };
        if let Some(o) = offers.iter().find(|o| o.language == lang && o.forced == forced && o.score > score) {
            if save(state, &v, o, forced, false).await.is_ok() {
                n += 1;
            }
        }
    }
    Ok(n)
}

/// The scheduled pass: index, search what's missing (gently), upgrade.
pub async fn run(state: &AppState) -> anyhow::Result<String> {
    if !state.settings.bool("subtitles.download") {
        return Ok("Off".into());
    }
    let profile = Profile::from(state);
    if profile.languages.is_empty() {
        return Ok("No languages chosen".into());
    }
    let every = TimeDelta::hours(state.settings.number("subtitles.every_hours").max(1));
    let mut budget = state.settings.number("subtitles.searches_per_pass").max(1);
    let searched: HashMap<(i64, String, bool), (i64, String)> = sqlx::query_as::<_, (i64, String, bool, i64, String)>("SELECT media_file_id, language, forced, attempts, last_at FROM subtitle_searches")
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .map(|(f, l, fo, a, t)| ((f, l, fo), (a, t)))
        .collect();
    let now = Utc::now();
    let (mut missing_total, mut saved, mut looked) = (0, 0, 0);
    let mut wanted = Vec::new();
    for v in videos(state, None).await? {
        let (_, missing) = state_of(state, &v, &profile).await?;
        missing_total += missing.len();
        if !missing.is_empty() {
            let (attempts, last) = missing.iter().filter_map(|(l, f)| searched.get(&(v.file_id, l.clone(), *f))).max_by_key(|(a, _)| *a).cloned().unwrap_or((0, String::new()));
            wanted.push(matinee_core::SubtitleWanted {
                file_id: v.file_id,
                title_id: v.title_id,
                kind: v.kind.clone(),
                title: v.title.clone(),
                label: v.label.clone(),
                missing: missing.iter().map(|(l, f)| if *f { format!("{l} (forced)") } else { l.clone() }).collect(),
                attempts,
                last_searched: (!last.is_empty()).then_some(last),
            });
        }
        let due_now: Vec<(String, bool)> = missing
            .into_iter()
            .filter(|(l, f)| searched.get(&(v.file_id, l.clone(), *f)).is_none_or(|(a, t)| due(*a, t, now, every)))
            .collect();
        if due_now.is_empty() || budget <= 0 {
            continue;
        }
        budget -= 1;
        looked += 1;
        match fill(state, &v, &due_now).await {
            Ok(n) => saved += n,
            Err(e) => tracing::debug!("subtitles for {}: {e:#}", v.path),
        }
    }
    *super::api::WANTED.lock().unwrap() = wanted;
    let up = upgrades(state, &mut budget).await?;
    Ok(format!("{missing_total} missing; searched {looked} files, saved {saved}, upgraded {up}"))
}

/// Right after an import: subtitles for the new files straight away.
pub async fn after_import(state: AppState, paths: Vec<String>) {
    if !state.settings.bool("subtitles.download") {
        return;
    }
    let profile = Profile::from(&state);
    for p in paths {
        let id: Option<i64> = sqlx::query_scalar("SELECT id FROM media_files WHERE path = ? AND present = 1").bind(&p).fetch_optional(&state.db).await.ok().flatten();
        let Some(id) = id else { continue };
        let Ok(Some(v)) = videos(&state, Some(id)).await.map(|v| v.into_iter().next()) else { continue };
        if let Ok((_, missing)) = state_of(&state, &v, &profile).await
            && let Err(e) = fill(&state, &v, &missing).await
        {
            tracing::debug!("subtitles for {p}: {e:#}");
        }
    }
}

/// The cues of a saved subtitle file (SubRip or WebVTT, or ASS dialogue).
pub fn cues_of(body: &str) -> Vec<Cue> {
    if text::format_of(body) == "ass" { text::ass_cues(body) } else { text::parse_srt(body) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecars_and_profiles() {
        let v = Path::new("/m/Show/Show - S01E01 - Pilot WEBDL-1080p.mkv");
        assert_eq!(parse_sidecar(v, Path::new("/m/Show/Show - S01E01 - Pilot WEBDL-1080p.en.srt")), Some(("eng".into(), false, false)));
        assert_eq!(parse_sidecar(v, Path::new("/m/Show/Show - S01E01 - Pilot WEBDL-1080p.eng.hi.forced.ass")), Some(("eng".into(), true, true)));
        assert_eq!(parse_sidecar(v, Path::new("/m/Show/Show - S01E01 - Pilot WEBDL-1080p.English.SDH.srt")), Some(("eng".into(), true, false)));
        assert_eq!(parse_sidecar(v, Path::new("/m/Show/Show - S01E01 - Pilot WEBDL-1080p.srt")), Some(("und".into(), false, false)));
        assert_eq!(parse_sidecar(v, Path::new("/m/Show/Other.en.srt")), None);
        assert_eq!(sidecar_name(v, "eng", true, false, "srt"), Path::new("/m/Show/Show - S01E01 - Pilot WEBDL-1080p.en.hi.srt"));

        let mut p = Profile { languages: vec!["eng".into(), "spa".into()], hearing_impaired: "either".into(), forced: "off".into(), embedded: "text".into(), skip_audio: false };
        let image_eng = Have { language: "eng".into(), embedded: true, image: true, ..Default::default() };
        assert_eq!(p.missing(&[image_eng.clone()], &[]), [("eng".to_owned(), false), ("spa".to_owned(), false)]);
        p.embedded = "any".into();
        assert_eq!(p.missing(&[image_eng], &[]), [("spa".to_owned(), false)]);
        p.skip_audio = true;
        assert_eq!(p.missing(&[], &["spa".into()]), [("eng".to_owned(), false)]);
        p.hearing_impaired = "never".into();
        p.skip_audio = false;
        assert_eq!(p.missing(&[Have { language: "eng".into(), hi: true, ..Default::default() }], &[]).len(), 2);
        p.forced = "also".into();
        assert_eq!(p.wanted().len(), 4);
        // Adaptive searching.
        let now = Utc::now();
        let hour_ago = (now - TimeDelta::hours(7)).to_rfc3339();
        assert!(due(1, &hour_ago, now, TimeDelta::hours(6)));
        assert!(!due(5, &hour_ago, now, TimeDelta::hours(6)));
        assert!(!due(9, &(now - TimeDelta::days(3)).to_rfc3339(), now, TimeDelta::hours(6)));
    }
}
