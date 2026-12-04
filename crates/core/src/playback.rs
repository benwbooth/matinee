//! Playback: what a client can play, and what the server decides.

use serde::{Deserialize, Serialize};

/// What the client can decode (from MediaSource.isTypeSupported in a browser).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClientCaps {
    pub h264: bool,
    pub hevc: bool,
    pub av1: bool,
    pub vp9: bool,
    pub aac: bool,
    pub ac3: bool,
    pub eac3: bool,
    pub opus: bool,
    pub flac: bool,
    /// Can show HDR10/HLG itself (otherwise HDR is tone mapped).
    pub hdr: bool,
    /// Plays Matroska files directly.
    pub mkv: bool,
    /// Largest picture height worth sending (screen size, or a bandwidth cap).
    pub max_height: u32,
    /// Bits per second the connection can take; 0 = unlimited (LAN).
    pub max_bitrate: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayRequest {
    pub file_id: Option<i64>,
    pub episode_id: Option<i64>,
    pub title_id: Option<i64>,
    /// Seconds into the video; None = resume where this person left off.
    pub start: Option<f64>,
    pub caps: ClientCaps,
    /// Audio stream (index among audio streams).
    pub audio: Option<usize>,
    /// An image subtitle to burn in (index among subtitle streams).
    pub burn_subtitle: Option<usize>,
    /// Crop black bars on the server (for clients that can't, like Chromecast).
    #[serde(default)]
    pub crop: bool,
    /// Ask for a transcode even if direct play would work (e.g. lower bitrate).
    #[serde(default)]
    pub force_transcode: bool,
    /// Stream a release (debrid) instead of a file on the drive.
    pub source: Option<crate::SourceRef>,
    /// Play privately: nothing about this playback is recorded (owners and
    /// adults only; a kid's watching is always recorded).
    #[serde(default)]
    pub private: bool,
    /// The client wants a whole-film (VOD) HLS playlist: seekable anywhere,
    /// its times the video's own (AVPlayer shows a growing one as live).
    #[serde(default)]
    pub vod_hls: bool,
    /// Stream `source` only if Premiumize already has it: never fetch it
    /// into the cloud or stream the torrent.
    #[serde(default)]
    pub debrid_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaTrack {
    pub index: usize,
    pub language: String,
    pub title: String,
    pub codec: String,
    pub channels: Option<u32>,
    pub default: bool,
    pub forced: bool,
    /// Subtitles: a WebVTT URL for text subtitles (None for image ones).
    pub url: Option<String>,
    /// Subtitles: needs burning in (PGS, VobSub).
    pub image: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayInfo {
    pub session: String,
    /// direct, remux or transcode
    pub method: String,
    /// Why not direct play, in words.
    pub reason: String,
    pub url: String,
    /// HLS playlist (needs hls.js or native HLS) or a plain file.
    pub hls: bool,
    /// Where this stream starts in the video (HLS sessions start at `start`).
    pub start: f64,
    /// Where to begin watching, in the video: the resume point (or the
    /// start asked for). Direct play seeks there itself.
    #[serde(default)]
    pub resume: f64,
    /// A whole-film HLS playlist: its times are the video's (`start` is 0).
    #[serde(default)]
    pub vod: bool,
    pub duration: f64,
    pub audio: Vec<MediaTrack>,
    pub audio_selected: usize,
    pub subtitles: Vec<MediaTrack>,
    pub title: String,
    pub subtitle: Option<String>,
    pub title_id: Option<i64>,
    pub episode_id: Option<i64>,
    pub file_id: i64,
    pub next_episode: Option<i64>,
    pub previous_episode: Option<i64>,
    /// Streaming a pack: the release to play `next_episode` /
    /// `previous_episode` from (the same one, so a season plays straight
    /// through). None: that episode is a file on the drive.
    #[serde(default)]
    pub next_source: Option<crate::SourceRef>,
    #[serde(default)]
    pub previous_source: Option<crate::SourceRef>,
    pub poster: Option<String>,
    pub fanart: Option<String>,
    pub auto_crop: bool,
    /// Video size, for crop maths.
    pub width: u32,
    pub height: u32,
    /// The subtitle to start with (an `index` in `subtitles`), from the
    /// person's preference: the best track in their language when they have
    /// subtitles on, else forced subtitles for the audio's language. None:
    /// start without (or, with `subtitle_language` set, look online).
    #[serde(default)]
    pub subtitle_pick: Option<usize>,
    /// The person's subtitle language (ISO 639-2, "eng") when they have
    /// subtitles on, else empty. With no `subtitle_pick`, players search
    /// online subtitles straight away and start the best one in it.
    #[serde(default)]
    pub subtitle_language: String,
}

/// `POST /api/progress`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressReport {
    pub file_id: i64,
    pub position: f64,
    pub duration: f64,
    #[serde(default)]
    pub ended: bool,
    #[serde(default)]
    pub session: Option<String>,
}
