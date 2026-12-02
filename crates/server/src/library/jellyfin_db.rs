//! Jellyfin's own database, read from a copy (mounted read-only; nothing is
//! ever written to it): everyone's watched marks and resume points after the
//! Jellyfin container is retired. Matched to library files by path.

use crate::AppState;
use crate::library::import::map_path;
use sqlx::Row;
use std::path::Path;

/// One person's mark on one file.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// Jellyfin user name, lower case.
    pub user: String,
    /// The file, as Matinee sees it.
    pub path: String,
    pub played: bool,
    /// Seconds in.
    pub position: i64,
    pub play_count: i64,
    pub last_played: Option<String>,
    pub favorite: bool,
}

/// Every file someone watched, started or marked favourite. None when the
/// database isn't there (`library.jellyfin_db` empty or not mounted).
pub async fn marks(state: &AppState) -> anyhow::Result<Option<Vec<Mark>>> {
    let file = state.settings.text("library.jellyfin_db");
    if file.trim().is_empty() {
        return Ok(None);
    }
    let Some((db, _tmp)) = crate::retention::legacy::open_copy(state, Path::new(file.trim())).await? else { return Ok(None) };
    let rows = sqlx::query(
        "SELECT u.Username AS user, b.Path AS path, d.Played AS played, d.PlaybackPositionTicks AS ticks, d.PlayCount AS count,
                d.LastPlayedDate AS last, d.IsFavorite AS fav
         FROM UserData d JOIN Users u ON u.Id = d.UserId JOIN BaseItems b ON b.Id = d.ItemId
         WHERE b.Path IS NOT NULL AND b.Path <> '' AND (d.Played = 1 OR d.PlaybackPositionTicks > 0 OR d.IsFavorite = 1)",
    )
    .fetch_all(&db)
    .await?;
    db.close().await;
    Ok(Some(
        rows.into_iter()
            .map(|r| Mark {
                user: r.get::<String, _>("user").to_lowercase(),
                path: map_path(state, &r.get::<String, _>("path")),
                played: r.get::<i64, _>("played") != 0,
                position: r.get::<i64, _>("ticks") / 10_000_000,
                play_count: r.get("count"),
                // "2026-11-21 06:11:04.374618" → RFC 3339, as Matinee keeps times.
                last_played: r.get::<Option<String>, _>("last").map(|t| {
                    let t = t.trim().replacen(' ', "T", 1);
                    if t.ends_with('Z') || t.contains('+') { t } else { format!("{t}Z") }
                }),
                favorite: r.get::<i64, _>("fav") != 0,
            })
            .collect(),
    ))
}

/// Copies the marks to Matinee accounts with the same user name (Jellyfin's
/// administrator, `library.jellyfin_username`, counts as the owner when no
/// name matches), where Matinee has nothing for that title or episode yet:
/// Jellyfin no longer changes, so Matinee's own watching always wins.
/// Returns how many marks were copied.
pub async fn import(state: &AppState) -> anyhow::Result<usize> {
    let Some(marks) = marks(state).await? else { return Ok(0) };
    let users: Vec<(i64, String, String, String)> = sqlx::query_as("SELECT id, username, display_name, role FROM users ORDER BY id").fetch_all(&state.db).await?;
    let admin = state.settings.text("library.jellyfin_username").trim().to_lowercase();
    let owner = users.iter().find(|u| u.3 == "owner").map(|u| u.0);
    let account = |name: &str| -> Option<i64> {
        users.iter().find(|(_, u, d, _)| u == name || d.to_lowercase() == name).map(|u| u.0).or_else(|| (name == admin).then_some(owner).flatten())
    };
    let mut n = 0;
    for m in marks {
        let Some(uid) = account(&m.user) else { continue };
        let file: Option<(Option<i64>, Option<i64>)> = sqlx::query_as("SELECT title_id, episode_id FROM media_files WHERE path = ?").bind(&m.path).fetch_optional(&state.db).await?;
        let Some((title_id, episode_id)) = file else { continue };
        let (t, e) = if episode_id.is_some() { (None, episode_id) } else { (title_id, None) };
        if t.is_none() && e.is_none() {
            continue;
        }
        let conflict = if t.is_some() { "(user_id, title_id) WHERE title_id IS NOT NULL" } else { "(user_id, episode_id) WHERE episode_id IS NOT NULL" };
        let r = sqlx::query(&format!(
            "INSERT INTO watch_state (user_id, title_id, episode_id, played, position, play_count, last_played, favorite) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT {conflict} DO NOTHING"
        ))
        .bind(uid)
        .bind(t)
        .bind(e)
        .bind(m.played)
        .bind(if m.played { 0 } else { m.position })
        .bind(m.play_count)
        .bind(&m.last_played)
        .bind(m.favorite)
        .execute(&state.db)
        .await?;
        n += r.rows_affected() as usize;
    }
    Ok(n)
}

/// Cast photos Jellyfin kept on disk (`jf:Items/<id>/Images/Primary`, from
/// before it was retired): the file for an item id, under
/// `library.jellyfin_metadata` (Jellyfin's metadata folder, read-only).
pub async fn image_file(state: &AppState, item: &str) -> anyhow::Result<Option<std::path::PathBuf>> {
    static MAP: tokio::sync::Mutex<Option<std::collections::HashMap<String, String>>> = tokio::sync::Mutex::const_new(None);
    let root = state.settings.text("library.jellyfin_metadata");
    if root.trim().is_empty() {
        return Ok(None);
    }
    let mut map = MAP.lock().await;
    if map.is_none() {
        let file = state.settings.text("library.jellyfin_db");
        let Some((db, _tmp)) = crate::retention::legacy::open_copy(state, Path::new(file.trim())).await? else { return Ok(None) };
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT lower(replace(ItemId, '-', '')), Path FROM BaseItemImageInfos WHERE ImageType = 0 AND Path LIKE '/config/data/metadata/%'",
        )
        .fetch_all(&db)
        .await?;
        db.close().await;
        *map = Some(rows.into_iter().collect());
    }
    let Some(path) = map.as_ref().and_then(|m| m.get(&item.to_lowercase())) else { return Ok(None) };
    let rel = path.trim_start_matches("/config/data/metadata/");
    // Only plain names below the metadata folder.
    if Path::new(rel).components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Ok(None);
    }
    Ok(Some(Path::new(root.trim()).join(rel)))
}
