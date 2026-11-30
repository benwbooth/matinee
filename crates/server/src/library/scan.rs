//! Scanning the media folders: finds video files the old apps don't know
//! about, links them to titles by folder (and to episodes by SxxEyy), and
//! marks files that disappeared. Never marks anything missing while a root
//! isn't mounted (a missing drive must never look like deleted media).

use crate::AppState;
use chrono::Utc;
use std::collections::HashSet;
use std::path::Path;

const VIDEO: [&str; 10] = ["mkv", "mp4", "m4v", "avi", "ts", "m2ts", "webm", "mov", "wmv", "mpg"];

fn walk(dir: &Path, out: &mut Vec<(String, u64)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            // Skip hidden and sample folders.
            let name = e.file_name().to_string_lossy().to_lowercase();
            if !name.starts_with('.') && name != "sample" && name != "samples" {
                walk(&path, out);
            }
        } else if ft.is_file() {
            let ext = path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let name = path.file_name().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if VIDEO.contains(&ext.as_str()) && !name.contains("sample") {
                out.push((path.to_string_lossy().into_owned(), e.metadata().map(|m| m.len()).unwrap_or(0)));
            }
        }
    }
}

/// (season, episode) from a file name: S01E02, 1x02.
pub fn episode_number(name: &str) -> Option<(i64, i64)> {
    let lower = name.to_lowercase();
    let b = lower.as_bytes();
    for i in 0..b.len() {
        if b[i] == b's' && i + 1 < b.len() && b[i + 1].is_ascii_digit() {
            let rest = &lower[i + 1..];
            let s_end = rest.find(|c: char| !c.is_ascii_digit())?;
            if rest[s_end..].starts_with('e') {
                let e_part = &rest[s_end + 1..];
                let e_end = e_part.find(|c: char| !c.is_ascii_digit()).unwrap_or(e_part.len());
                if e_end > 0 {
                    return Some((rest[..s_end].parse().ok()?, e_part[..e_end].parse().ok()?));
                }
            }
        }
    }
    let x = lower.find(|c: char| c == 'x')?;
    let before: String = lower[..x].chars().rev().take_while(char::is_ascii_digit).collect::<String>().chars().rev().collect();
    let after: String = lower[x + 1..].chars().take_while(char::is_ascii_digit).collect();
    (!before.is_empty() && !after.is_empty() && before.len() <= 2).then(|| Some((before.parse().ok()?, after.parse().ok()?))).flatten()
}

pub async fn run(state: &AppState) -> anyhow::Result<String> {
    let roots = state.settings.list("library.roots");
    let mounted: Vec<String> = roots.iter().filter(|r| Path::new(r).is_dir() && std::fs::read_dir(r).map(|mut d| d.next().is_some()).unwrap_or(false)).cloned().collect();
    if mounted.is_empty() {
        anyhow::bail!("none of the library folders are there ({}); nothing scanned", roots.join(", "));
    }
    let roots2 = mounted.clone();
    let found: Vec<(String, u64)> = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for r in &roots2 {
            walk(Path::new(r), &mut out);
        }
        out
    })
    .await?;
    let on_disk: HashSet<String> = found.iter().map(|(p, _)| p.clone()).collect();
    let known: Vec<(i64, String, bool)> = sqlx::query_as("SELECT id, path, present FROM media_files").fetch_all(&state.db).await?;
    let known_paths: HashSet<String> = known.iter().map(|(_, p, _)| p.clone()).collect();
    // Files under a scanned root that are gone (or back).
    let mut missing = 0;
    for (id, path, present) in &known {
        if !mounted.iter().any(|r| path.starts_with(&format!("{}/", r.trim_end_matches('/')))) {
            continue;
        }
        let now_present = on_disk.contains(path);
        if now_present != *present {
            sqlx::query("UPDATE media_files SET present = ? WHERE id = ?").bind(now_present).bind(id).execute(&state.db).await?;
            if !now_present {
                missing += 1;
            }
        }
    }
    // New files: link to the title whose folder holds them.
    let titles: Vec<(i64, String, String)> = sqlx::query_as("SELECT id, path, kind FROM titles WHERE path IS NOT NULL AND path != ''").fetch_all(&state.db).await?;
    let mut added = 0;
    for (path, size) in found.iter().filter(|(p, _)| !known_paths.contains(p)) {
        let title = titles.iter().filter(|(_, tp, _)| path.starts_with(&format!("{}/", tp.trim_end_matches('/')))).max_by_key(|(_, tp, _)| tp.len());
        let (title_id, episode_id) = match title {
            Some((tid, _, kind)) if kind != "movie" => {
                let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let ep = match episode_number(&name) {
                    Some((s, e)) => sqlx::query_scalar::<_, i64>("SELECT id FROM episodes WHERE title_id = ? AND season = ? AND number = ?").bind(tid).bind(s).bind(e).fetch_optional(&state.db).await?,
                    None => None,
                };
                (Some(*tid), ep)
            }
            Some((tid, _, _)) => (Some(*tid), None),
            None => (None, None),
        };
        sqlx::query("INSERT OR IGNORE INTO media_files (title_id, episode_id, path, size, added_at, present) VALUES (?, ?, ?, ?, ?, 1)")
            .bind(title_id)
            .bind(episode_id)
            .bind(path)
            .bind(*size as i64)
            .bind(Utc::now().to_rfc3339())
            .execute(&state.db)
            .await?;
        added += 1;
    }
    // Files nothing matched before: try again (their title may have arrived since).
    let loose: Vec<(i64, String)> = sqlx::query_as("SELECT id, path FROM media_files WHERE title_id IS NULL AND present = 1").fetch_all(&state.db).await?;
    let mut rematched = 0;
    for (id, path) in loose {
        let Some((tid, _, kind)) = titles.iter().filter(|(_, tp, _)| path.starts_with(&format!("{}/", tp.trim_end_matches('/')))).max_by_key(|(_, tp, _)| tp.len()) else { continue };
        let ep = if kind != "movie" {
            match episode_number(&Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()) {
                Some((s, e)) => sqlx::query_scalar::<_, i64>("SELECT id FROM episodes WHERE title_id = ? AND season = ? AND number = ?").bind(tid).bind(s).bind(e).fetch_optional(&state.db).await?,
                None => None,
            }
        } else {
            None
        };
        sqlx::query("UPDATE media_files SET title_id = ?, episode_id = ? WHERE id = ?").bind(tid).bind(ep).bind(id).execute(&state.db).await?;
        rematched += 1;
    }
    let still: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_files WHERE title_id IS NULL AND present = 1").fetch_one(&state.db).await?;
    Ok(format!("{} video files; {added} new, {missing} gone, {rematched} matched now, {still} not matched to a title", found.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episode_numbers() {
        assert_eq!(episode_number("Show - S13E01 - 13 WEBDL-2160p.mkv"), Some((13, 1)));
        assert_eq!(episode_number("show.s01e102.mkv"), Some((1, 102)));
        assert_eq!(episode_number("Show 2x05.mkv"), Some((2, 5)));
        assert_eq!(episode_number("Movie (2024) 2160p.mkv"), None);
    }
}
