//! Artwork: fetched once from the artwork sites (or Jellyfin, or the photos
//! retired Jellyfin kept on disk), resized to the
//! width a page asks for, and kept in /data/images. Only known artwork hosts
//! are fetched, so the endpoint can't be used to reach anything else.

use crate::AppState;
use crate::auth::User;
use crate::error::{AppError, AppResult};
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;

const HOSTS: [&str; 10] = ["artworks.thetvdb.com", "www.thetvdb.com", "thetvdb.com", "image.tmdb.org", "sportarr.net", "assets.fanart.tv", "m.media-amazon.com", "images.metahub.space", "live.metahub.space", "episodes.metahub.space"];
const WIDTHS: [u32; 6] = [92, 185, 300, 500, 780, 1280];

#[derive(Deserialize)]
pub struct ImgQuery {
    src: String,
    #[serde(default)]
    w: u32,
}

fn allowed(src: &str) -> bool {
    if src.starts_with("jf:Items/") {
        return src[3..].chars().all(|c| c.is_ascii_alphanumeric() || c == '/');
    }
    let Some(rest) = src.strip_prefix("https://").or_else(|| src.strip_prefix("http://")) else { return false };
    let host = rest.split(['/', '?', ':']).next().unwrap_or("");
    HOSTS.contains(&host)
}

async fn fetch(state: &AppState, src: &str) -> anyhow::Result<Vec<u8>> {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).build()?;
    let res = if let Some(path) = src.strip_prefix("jf:") {
        let Some(jf) = super::import::Jellyfin::sign_in(state).await? else {
            // Jellyfin retired: the photo it kept on disk.
            let id = path.strip_prefix("Items/").and_then(|p| p.split('/').next()).unwrap_or_default();
            let file = super::jellyfin_db::image_file(state, id).await?.ok_or_else(|| anyhow::anyhow!("no picture for that"))?;
            return Ok(tokio::fs::read(&file).await?);
        };
        http.get(format!("{}/{path}?maxWidth=1280", jf.base)).header("X-Emby-Token", &jf.token).send().await?
    } else {
        http.get(src).send().await?
    };
    if !res.status().is_success() {
        anyhow::bail!("HTTP {}", res.status().as_u16());
    }
    Ok(res.bytes().await?.to_vec())
}

pub async fn image(State(state): State<AppState>, _user: User, Query(q): Query<ImgQuery>) -> AppResult<Response> {
    serve(&state, &q.src, q.w).await
}

/// An artwork image, resized to about `w` pixels wide and cached.
pub async fn serve(state: &AppState, src: &str, w: u32) -> AppResult<Response> {
    if !allowed(src) {
        return Err(AppError::NotFound);
    }
    // Snap to a few sizes so the cache stays small.
    let width = WIDTHS.iter().copied().find(|x| *x >= w).unwrap_or(0);
    let hash = hex::encode(Sha256::digest(src.as_bytes()));
    let dir = state.config.data_dir.join("images").join(&hash[..2]);
    let file = dir.join(format!("{hash}-{width}.jpg"));
    let bytes = match tokio::fs::read(&file).await {
        Ok(b) => b,
        Err(_) => {
            let original = dir.join(format!("{hash}-orig"));
            let raw = match tokio::fs::read(&original).await {
                Ok(b) => b,
                Err(_) => {
                    let b = fetch(state, src).await.map_err(|e| AppError::BadRequest(format!("couldn't get the image: {e:#}")))?;
                    tokio::fs::create_dir_all(&dir).await?;
                    tokio::fs::write(&original, &b).await?;
                    b
                }
            };
            let resized = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
                let img = image::load_from_memory(&raw)?;
                let img = if width > 0 && img.width() > width { img.resize(width, u32::MAX, image::imageops::FilterType::Lanczos3) } else { img };
                let mut out = std::io::Cursor::new(Vec::new());
                let rgb = img.to_rgb8();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 84).encode_image(&rgb)?;
                Ok(out.into_inner())
            })
            .await
            .map_err(anyhow::Error::from)??;
            tokio::fs::write(&file, &resized).await?;
            resized
        }
    };
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=2592000, immutable")], bytes).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_artwork_hosts() {
        assert!(allowed("https://artworks.thetvdb.com/banners/posters/1.jpg"));
        assert!(allowed("https://image.tmdb.org/t/p/original/x.jpg"));
        assert!(allowed("jf:Items/abc123/Images/Primary"));
        assert!(!allowed("http://pia-vpn:8080/api/v2/app/preferences"));
        assert!(!allowed("https://image.tmdb.org.evil.com/x"));
        assert!(!allowed("jf:Items/../../Users"));
        assert!(!allowed("file:///etc/passwd"));
    }
}
