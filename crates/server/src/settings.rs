//! The settings store: every option Matinee has, with an explanation, a
//! default and limits. Only values changed from the default are stored, so a
//! new default reaches everyone who never touched it, and an upgrade never
//! overwrites a choice someone made.

use crate::AppState;
use crate::auth::Owner;
use crate::error::{AppResult, bad};
use crate::events::EventInput;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use matinee_core::{Level, Setting, SettingKind, SettingsUpdate};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

struct Def {
    key: &'static str,
    section: &'static str,
    label: &'static str,
    help: &'static str,
    kind: fn() -> SettingKind,
    default: fn() -> Value,
}

fn number(min: i64, max: i64, unit: &'static str) -> SettingKind {
    SettingKind::Number { min, max, unit: unit.into() }
}

const DEFS: &[Def] = &[
    Def {
        key: "general.server_name",
        section: "General",
        label: "Server name",
        help: "Shown in the browser tab, on the Chromecast and in notifications.",
        kind: || SettingKind::Text,
        default: || json!("Matinee"),
    },
    Def {
        key: "general.public_url",
        section: "General",
        label: "Address",
        help: "How family devices reach Matinee. Used in notification links and calendar feeds.",
        kind: || SettingKind::Text,
        default: || json!("https://matinee.benwbooth-nixos.duckdns.org"),
    },
    Def {
        key: "history.keep_days",
        section: "History",
        label: "Keep history for",
        help: "Older history entries are removed by the daily cleanup.",
        kind: || number(7, 3650, "days"),
        default: || json!(180),
    },
    Def {
        key: "backup.every_hours",
        section: "Backups",
        label: "Back up every",
        help: "A copy of Matinee's database (accounts, settings, history). Media files are never included.",
        kind: || number(1, 720, "hours"),
        default: || json!(24),
    },
    Def {
        key: "backup.keep",
        section: "Backups",
        label: "Backups to keep",
        help: "Older scheduled backups are deleted. Manual and uploaded ones are kept until you delete them.",
        kind: || number(1, 100, "backups"),
        default: || json!(7),
    },
    Def {
        key: "health.media_path",
        section: "Health",
        label: "Media drive",
        help: "Where movies, shows and downloads live. Matinee refuses to clean up anything while this isn't mounted.",
        kind: || SettingKind::Text,
        default: || json!("/mnt/stuff"),
    },
    Def {
        key: "health.min_free_percent",
        section: "Health",
        label: "Warn when free space is below",
        help: "Free space on the media drive. Below half of this it becomes an error (the janitor's emergency floor is 10%).",
        kind: || number(1, 50, "%"),
        default: || json!(10),
    },
    Def {
        key: "health.containers",
        section: "Health",
        label: "Containers to watch",
        help: "Docker containers Matinee relies on. A stopped or unhealthy one shows up on the Status page.",
        kind: || SettingKind::List,
        default: || json!(["pia_vpn", "qbittorrent_vpn", "qbittorrent_port_update", "vpn_proxy"]),
    },
    Def {
        key: "health.docker_url",
        section: "Health",
        label: "Docker status address",
        help: "The read-only Docker socket proxy Matinee asks for container states.",
        kind: || SettingKind::Text,
        default: || json!("http://docker-proxy:2375"),
    },
    Def {
        key: "streams.phone_max_gb",
        section: "Streams",
        label: "Phone: largest stream",
        help: "On a phone or tablet, streams bigger than this are hidden (Show bigger ones still lists them). A phone shows 1080p at most, so a 60 GB Blu-ray only costs time and data. 0: no limit.",
        kind: || number(0, 200, "GB"),
        default: || json!(10),
    },
    Def {
        key: "streams.phone_quality",
        section: "Streams",
        label: "Phone: preferred quality",
        help: "Listed first on a phone or tablet (after the Instant ones Premiumize already has), then lower qualities, then higher.",
        kind: || SettingKind::Choice { options: vec![("2160".into(), "4K".into()), ("1080".into(), "1080p".into()), ("720".into(), "720p".into())] },
        default: || json!("1080"),
    },
    Def {
        key: "streams.computer_max_gb",
        section: "Streams",
        label: "Computer: largest stream",
        help: "In the desktop app, streams bigger than this are hidden (Show bigger ones still lists them). 20 GB fits a good 4K film; full Blu-ray copies run 40-80 GB. 0: no limit.",
        kind: || number(0, 200, "GB"),
        default: || json!(20),
    },
    Def {
        key: "streams.computer_quality",
        section: "Streams",
        label: "Computer: preferred quality",
        help: "Listed first in the desktop app (after the Instant ones), then lower qualities, then higher.",
        kind: || SettingKind::Choice { options: vec![("2160".into(), "4K".into()), ("1080".into(), "1080p".into()), ("720".into(), "720p".into())] },
        default: || json!("2160"),
    },
    Def {
        key: "vpn.status_dir",
        section: "VPN",
        label: "VPN status folder",
        help: "Where the pia-vpn container writes status.json and forwarded_port.",
        kind: || SettingKind::Text,
        default: || json!("/pia"),
    },
    Def {
        key: "vpn.proxy_url",
        section: "VPN",
        label: "VPN proxy",
        help: "Everything Matinee does with torrent sites goes through this proxy inside the VPN: searches, signing in, Torrentio, FlareSolverr and .torrent downloads (BitTorrent itself runs inside the VPN in qBittorrent). Indexers at addresses inside the house (Jackett, Prowlarr) are reached directly. Discover and subtitles go directly. Empty: indexers are switched off rather than used without the VPN.",
        kind: || SettingKind::Text,
        default: || json!("http://pia-vpn:8888"),
    },
    Def {
        key: "qbit.url",
        section: "qBittorrent",
        label: "Address",
        help: "qBittorrent's web API, inside the VPN container.",
        kind: || SettingKind::Text,
        default: || json!("http://pia-vpn:8080"),
    },
    Def {
        key: "qbit.stream_keep_minutes",
        section: "qBittorrent",
        label: "Remove streamed torrents after",
        help: "Streaming a release that isn't on Premiumize goes through qBittorrent (category \"Matinee streams\"). Once nothing has played it for this long, the torrent and its files are removed, so streaming never fills the drive. Choosing Download instead keeps it.",
        kind: || number(5, 10080, "minutes"),
        default: || json!(30),
    },
    Def {
        key: "qbit.username",
        section: "qBittorrent",
        label: "User name",
        help: "qBittorrent's web UI login. Matinee is the only thing that signs in with it.",
        kind: || SettingKind::Text,
        default: || json!(env_or("MATINEE_QBIT_USERNAME", "admin")),
    },
    Def {
        key: "qbit.password",
        section: "qBittorrent",
        label: "Password",
        help: "Leave empty to use the one the server was started with (from home-services' .env).",
        kind: || SettingKind::Secret,
        default: || json!(env_or("MATINEE_QBIT_PASSWORD", "")),
    },
    Def {
        key: "discover.rows",
        section: "Discover",
        label: "Rows on Discover",
        help: "Which rows Discover shows, one per line: trending, popular_movies, popular_series, upcoming_movies, upcoming_series, top_movies, top_series, and genre rows such as genre_action, genre_comedy, genre_scifi, genre_horror, genre_crime_shows, genre_reality, genre_documentary. Empty shows them all; naming no genre_ row keeps every genre row.",
        kind: || SettingKind::List,
        default: || json!([]),
    },
    Def {
        key: "requests.movie_limit",
        section: "Requests",
        label: "Movie requests allowed",
        help: "How many movies each person may request per period (0 = no limit). A person's own limit in System › People wins. The owner is never limited.",
        kind: || number(0, 1000, "movies"),
        default: || json!(0),
    },
    Def {
        key: "requests.season_limit",
        section: "Requests",
        label: "Season requests allowed",
        help: "How many seasons each person may request per period (a whole show counts as one; 0 = no limit).",
        kind: || number(0, 1000, "seasons"),
        default: || json!(0),
    },
    Def {
        key: "requests.quota_days",
        section: "Requests",
        label: "Request limit period",
        help: "The period the limits above count over.",
        kind: || number(1, 365, "days"),
        default: || json!(7),
    },
    Def {
        key: "requests.radarr_profile",
        section: "Requests",
        label: "Radarr quality profile",
        help: "The profile requested movies get (its name, as in Radarr). Empty: Radarr's first.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "requests.radarr_root",
        section: "Requests",
        label: "Radarr folder",
        help: "Where requested movies go (one of Radarr's root folders). Empty: Radarr's first.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "requests.radarr_min_availability",
        section: "Requests",
        label: "Movies: get them once",
        help: "When Radarr looks for a requested movie.",
        kind: || SettingKind::Choice { options: vec![("announced".into(), "Announced".into()), ("inCinemas".into(), "In cinemas".into()), ("released".into(), "Released".into())] },
        default: || json!("released"),
    },
    Def {
        key: "requests.sonarr_profile",
        section: "Requests",
        label: "Sonarr quality profile",
        help: "The profile requested shows get (its name, as in Sonarr). Empty: Sonarr's first.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "requests.sonarr_root",
        section: "Requests",
        label: "Sonarr folder",
        help: "Where requested shows go (one of Sonarr's root folders). Empty: Sonarr's first.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "requests.sonarr_monitor_new",
        section: "Requests",
        label: "Follow new seasons",
        help: "Requested shows also get seasons that come out later.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "requests.tag_requests",
        section: "Requests",
        label: "Tag who asked",
        help: "Requested titles get a tag in Radarr/Sonarr naming who asked (matinee-chloe).",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "requests.seerr_dir",
        section: "Requests",
        label: "Seerr's folder",
        help: "Seerr's data folder, mounted read-only, for the one-time import of its requests and watchlist.",
        kind: || SettingKind::Text,
        default: || json!("/seerr"),
    },
    Def {
        key: "notify.ntfy_url",
        section: "Notifications",
        label: "ntfy topic",
        help: "Optional: an ntfy topic address (like https://ntfy.sh/some-long-random-name) that also gets request notifications, with Approve / Deny buttons. Web Push works without it.",
        kind: || SettingKind::Text,
        default: || json!(env_or("MATINEE_NTFY_URL", "")),
    },
    Def {
        key: "notify.ntfy_token",
        section: "Notifications",
        label: "ntfy access token",
        help: "For a protected ntfy topic.",
        kind: || SettingKind::Secret,
        default: || json!(env_or("MATINEE_NTFY_TOKEN", "")),
    },
    Def {
        key: "notify.ntfy_reply_url",
        section: "Notifications",
        label: "ntfy answers topic",
        help: "Where the notification buttons send answers (Matinee follows it). Empty: the topic above plus -answers.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "subtitles.languages",
        section: "Subtitles",
        label: "Languages",
        help: "The languages you want subtitles in, one per line as 3-letter codes (eng, spa, fre, ger ...). Used for files on the drive and for streams. Empty: every language (streams only).",
        kind: || SettingKind::List,
        default: || json!(["eng"]),
    },
    Def {
        key: "subtitles.download",
        section: "Subtitles",
        label: "Download subtitles for files",
        help: "Find and save subtitles for every movie and episode on the drive that's missing one of the languages above (Bazarr's job).",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "subtitles.every_hours",
        section: "Subtitles",
        label: "Look for missing subtitles every",
        help: "How often to search for subtitles that are still missing. Files that keep coming up empty are searched less often (daily, then weekly), so the sites aren't hammered.",
        kind: || number(1, 168, "hours"),
        default: || json!(6),
    },
    Def {
        key: "subtitles.searches_per_pass",
        section: "Subtitles",
        label: "Searches per pass",
        help: "At most this many files are searched each time, so a big backlog is worked through gently.",
        kind: || number(1, 1000, "files"),
        default: || json!(60),
    },
    Def {
        key: "subtitles.hearing_impaired",
        section: "Subtitles",
        label: "Hearing-impaired subtitles",
        help: "Subtitles that describe sounds ([door slams]). Either: take whichever is best. Required: only those. Never: only plain ones.",
        kind: || SettingKind::Choice { options: vec![("either".into(), "Either".into()), ("required".into(), "Required".into()), ("never".into(), "Never".into())] },
        default: || json!("either"),
    },
    Def {
        key: "subtitles.forced",
        section: "Subtitles",
        label: "Forced subtitles",
        help: "Forced subtitles only cover foreign-language parts (signs, a scene in another language). Off: want full subtitles. Also: full and forced. Only: just forced.",
        kind: || SettingKind::Choice { options: vec![("off".into(), "Full subtitles".into()), ("also".into(), "Full and forced".into()), ("only".into(), "Only forced".into())] },
        default: || json!("off"),
    },
    Def {
        key: "subtitles.embedded",
        section: "Subtitles",
        label: "Subtitles inside the file count",
        help: "Whether a subtitle track already inside the video counts as having that language. Text tracks play everywhere; picture tracks (from Blu-ray) only in some players.",
        kind: || SettingKind::Choice { options: vec![("text".into(), "Text tracks count".into()), ("any".into(), "Any track counts".into()), ("none".into(), "Don't count them".into())] },
        default: || json!("text"),
    },
    Def {
        key: "subtitles.skip_audio",
        section: "Subtitles",
        label: "Skip a language the audio is already in",
        help: "On: no English subtitles for a film whose audio is English.",
        kind: || SettingKind::Toggle,
        default: || json!(false),
    },
    Def {
        key: "subtitles.unknown_language",
        section: "Subtitles",
        label: "Untagged tracks are in",
        help: "Treat subtitle tracks with no language tag as this language (3-letter code). Empty: ignore them.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "subtitles.min_score_episodes",
        section: "Subtitles",
        label: "Minimum score for episodes",
        help: "How well a subtitle must match the episode file (Bazarr's score, in %). One made from this very file scores 100.",
        kind: || number(0, 100, "%"),
        default: || json!(90),
    },
    Def {
        key: "subtitles.min_score_movies",
        section: "Subtitles",
        label: "Minimum score for movies",
        help: "The same for movies.",
        kind: || number(0, 100, "%"),
        default: || json!(70),
    },
    Def {
        key: "subtitles.upgrade",
        section: "Subtitles",
        label: "Upgrade subtitles",
        help: "Keep looking for a better match for subtitles downloaded recently, and swap it in when one turns up.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "subtitles.upgrade_days",
        section: "Subtitles",
        label: "Upgrade for",
        help: "How long after downloading to keep looking for a better one.",
        kind: || number(1, 60, "days"),
        default: || json!(7),
    },
    Def {
        key: "subtitles.upgrade_manual",
        section: "Subtitles",
        label: "Upgrade ones picked by hand too",
        help: "Off: a subtitle you chose yourself is left alone.",
        kind: || SettingKind::Toggle,
        default: || json!(false),
    },
    Def {
        key: "subtitles.sync",
        section: "Subtitles",
        label: "Sync timing automatically",
        help: "Line the subtitle up with the speech in the video when its score is below the thresholds below (Bazarr's automatic synchronization). One made from this very file is never touched.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "subtitles.sync_below_episodes",
        section: "Subtitles",
        label: "Sync episodes scoring below",
        help: "Sync happens when the subtitle's score is below this.",
        kind: || number(0, 100, "%"),
        default: || json!(96),
    },
    Def {
        key: "subtitles.sync_below_movies",
        section: "Subtitles",
        label: "Sync movies scoring below",
        help: "Sync happens when the subtitle's score is below this.",
        kind: || number(0, 100, "%"),
        default: || json!(86),
    },
    Def {
        key: "subtitles.sync_reference",
        section: "Subtitles",
        label: "Sync against",
        help: "How lines are lined up. With Whisper: lined up with the speech (or a subtitle inside the file), then checked against the words actually said, and the words win where the two disagree. A subtitle inside the file: faster and exact when there is one. The speech: lined up with when someone is talking. Lines that would show just before anyone speaks always start with the voice.",
        kind: || SettingKind::Choice { options: vec![("whisper".into(), "Checked by the words spoken (Whisper)".into()), ("embedded".into(), "A subtitle inside the file, else the speech".into()), ("audio".into(), "Always the speech".into())] },
        default: || json!("whisper"),
    },
    Def {
        key: "subtitles.whisper_model",
        section: "Subtitles",
        label: "Whisper model",
        help: "The whisper.cpp model file (ggml-*.bin) for syncing by the words spoken and for writing subtitles nobody has made. Runs on the graphics card. Empty or missing: not used.",
        kind: || SettingKind::Text,
        default: || json!("/whisper/ggml-small.bin"),
    },
    Def {
        key: "subtitles.whisper_fallback",
        section: "Subtitles",
        label: "Write subtitles when none can be found",
        help: "After a few searches come up empty, Whisper writes subtitles from what's said (Bazarr's Whisper fallback). In the spoken language, or English translated from it. They're replaced as soon as real ones turn up.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "subtitles.sync_max_offset",
        section: "Subtitles",
        label: "Largest timing change",
        help: "A sync that would move lines further than this is thrown away (it's probably wrong).",
        kind: || number(5, 600, "seconds"),
        default: || json!(60),
    },
    Def {
        key: "subtitles.common_fixes",
        section: "Subtitles",
        label: "Tidy downloaded subtitles",
        help: "Remove ads at the start and end, stray spaces and empty lines, and fix lines whose times run backwards.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "subtitles.remove_hi",
        section: "Subtitles",
        label: "Remove sound descriptions",
        help: "Strip [door slams], (laughs) and SPEAKER: labels from downloaded subtitles.",
        kind: || SettingKind::Toggle,
        default: || json!(false),
    },
    Def {
        key: "subtitles.addons",
        section: "Subtitles",
        label: "Stremio subtitle add-ons",
        help: "Subtitle sources that speak Stremio's add-on protocol, one address per line. The first is OpenSubtitles (no account needed).",
        kind: || SettingKind::List,
        default: || json!(["https://opensubtitles-v3.strem.io"]),
    },
    Def {
        key: "subtitles.opensubtitles_key",
        section: "Subtitles",
        label: "OpenSubtitles.com API key",
        help: "Optional: a free API key from opensubtitles.com (Profile › API consumers) adds its full search and release details.",
        kind: || SettingKind::Secret,
        default: || json!(""),
    },
    Def {
        key: "subtitles.opensubtitles_username",
        section: "Subtitles",
        label: "OpenSubtitles.com user name",
        help: "Optional: signing in raises the daily download limit.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "subtitles.opensubtitles_password",
        section: "Subtitles",
        label: "OpenSubtitles.com password",
        help: "Sync happens when the subtitle's score is below this.",
        kind: || SettingKind::Secret,
        default: || json!(""),
    },
    Def {
        key: "subtitles.machine_translated",
        section: "Subtitles",
        label: "Allow machine-translated subtitles",
        help: "OpenSubtitles.com also has machine- and AI-translated subtitles; off skips them.",
        kind: || SettingKind::Toggle,
        default: || json!(false),
    },
    Def {
        key: "indexers.definitions_url",
        section: "Indexers",
        label: "Definitions package",
        help: "Where the indexer definitions come from (Prowlarr's package, refreshed daily).",
        kind: || SettingKind::Text,
        default: || json!("https://indexers.prowlarr.com/master/11/package.zip"),
    },
    Def {
        key: "indexers.jackett_dir",
        section: "Indexers",
        label: "Jackett's indexer folder",
        help: "Jackett's Indexers folder, mounted read-only: Import brings its indexers and their settings across.",
        kind: || SettingKind::Text,
        default: || json!("/jackett"),
    },
    Def {
        key: "indexers.prowlarr_definitions",
        section: "Indexers",
        label: "Prowlarr's definitions folder",
        help: "Used until Matinee's own copy has been downloaded (optional).",
        kind: || SettingKind::Text,
        default: || json!("/prowlarr/Definitions"),
    },
    Def {
        key: "indexers.prowlarr_dir",
        section: "Indexers",
        label: "Prowlarr's folder",
        help: "Prowlarr's data folder (with prowlarr.db), mounted read-only: Import from Prowlarr brings its indexers across.",
        kind: || SettingKind::Text,
        default: || json!("/prowlarr"),
    },
    Def {
        key: "indexers.torrentio_url",
        section: "Indexers",
        label: "Torrentio",
        help: "Torrentio's address: its index of many torrent sites answers in about a second, so Stream shows releases straight away while your own indexers are still searching. Empty: don't use it.",
        kind: || SettingKind::Text,
        default: || json!("https://torrentio.strem.fun"),
    },
    Def {
        key: "indexers.cache_minutes",
        section: "Indexers",
        label: "Keep results for",
        help: "The same search within this time is answered from memory instead of asking the site again (fewer bans and limits). RSS checks keep results 10 minutes at most. 0 turns it off.",
        kind: || number(0, 240, "minutes"),
        default: || json!(30),
    },
    Def {
        key: "naming.tv_root",
        section: "Naming",
        label: "Shows folder",
        help: "Where new shows go (shows already in the library keep their folder).",
        kind: || SettingKind::Text,
        default: || json!("/mnt/stuff/Media/TV"),
    },
    Def {
        key: "naming.movie_root",
        section: "Naming",
        label: "Movies folder",
        help: "Where new movies go.",
        kind: || SettingKind::Text,
        default: || json!("/mnt/stuff/Media/Movies"),
    },
    Def {
        key: "naming.rename",
        section: "Naming",
        label: "Rename files",
        help: "Name imported files and folders by the formats below (otherwise keep the release's own name).",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "naming.series_folder",
        section: "Naming",
        label: "Show folder",
        help: "Tokens: {Series Title}, {Series TitleYear}, {Series Year}.",
        kind: || SettingKind::Text,
        default: || json!("{Series Title}"),
    },
    Def {
        key: "naming.season_folder",
        section: "Naming",
        label: "Season folder",
        help: "{season} or {season:00}.",
        kind: || SettingKind::Text,
        default: || json!("Season {season}"),
    },
    Def {
        key: "naming.specials_folder",
        section: "Naming",
        label: "Specials folder",
        help: "The folder for season 0.",
        kind: || SettingKind::Text,
        default: || json!("Specials"),
    },
    Def {
        key: "naming.episode_standard",
        section: "Naming",
        label: "Episode file",
        help: "Tokens: {Series Title}, {season:00}, {episode:00}, {Episode Title}, {Quality Full}, {Release Group}, {Air-Date}, {absolute:000}.",
        kind: || SettingKind::Text,
        default: || json!("{Series Title} - S{season:00}E{episode:00} - {Episode Title} {Quality Full}"),
    },
    Def {
        key: "naming.episode_daily",
        section: "Naming",
        label: "Daily show file",
        help: "For shows named by date (talk shows, news).",
        kind: || SettingKind::Text,
        default: || json!("{Series Title} - {Air-Date} - {Episode Title} {Quality Full}"),
    },
    Def {
        key: "naming.episode_anime",
        section: "Naming",
        label: "Anime file",
        help: "For anime (add {absolute:000} for the absolute number).",
        kind: || SettingKind::Text,
        default: || json!("{Series Title} - S{season:00}E{episode:00} - {Episode Title} {Quality Full}"),
    },
    Def {
        key: "naming.movie_folder",
        section: "Naming",
        label: "Movie folder",
        help: "Tokens: {Movie Title}, {Release Year}, {Movie TitleYear}, {ImdbId}, {TmdbId}.",
        kind: || SettingKind::Text,
        default: || json!("{Movie Title} ({Release Year})"),
    },
    Def {
        key: "naming.movie_file",
        section: "Naming",
        label: "Movie file",
        help: "Tokens: {Movie Title}, {Release Year}, {Quality Full}, {Release Group}, {Edition Tags}.",
        kind: || SettingKind::Text,
        default: || json!("{Movie Title} ({Release Year}) {Quality Full}"),
    },
    Def {
        key: "naming.sports_league_folder",
        section: "Naming",
        label: "League folder",
        help: "Sports: {Series} is the league.",
        kind: || SettingKind::Text,
        default: || json!("{Series}"),
    },
    Def {
        key: "naming.sports_season_folder",
        section: "Naming",
        label: "Sports season folder",
        help: "{Season} is the year.",
        kind: || SettingKind::Text,
        default: || json!("Season {Season}"),
    },
    Def {
        key: "naming.sports_file",
        section: "Naming",
        label: "Sports event file",
        help: "Sportarr's format: {Series} {Season}{Episode}{Part} {Event Title} {Quality Full} {Sportarr Id}. {Part} adds \" - pt3\" for a card part; {Sportarr Id} keeps the event's id in the name so it's always found again.",
        kind: || SettingKind::Text,
        default: || json!("{Series} - {Season}{Episode}{Part} - {Event Title} - {Quality Full} - {Sportarr Id}"),
    },
    Def {
        key: "naming.multi_episode_style",
        section: "Naming",
        label: "Several episodes in one file",
        help: "How a file holding more than one episode is numbered.",
        kind: || SettingKind::Choice { options: vec![("prefixed_range".into(), "S01E01-E03".into()), ("range".into(), "S01E01-03".into()), ("repeat".into(), "S01E01E02E03".into()), ("duplicate".into(), "S01E01.S01E02".into())] },
        default: || json!("prefixed_range"),
    },
    Def {
        key: "acquire.series_mode",
        section: "Acquisition",
        label: "Shows",
        help: "Shadow: Matinee decides what it would download and compares with Sonarr, but downloads nothing. Matinee: it downloads itself (only once Sonarr is switched off). Off: it doesn't look.",
        kind: || SettingKind::Choice { options: vec![("shadow".into(), "Shadow (compare with Sonarr)".into()), ("matinee".into(), "Matinee downloads".into()), ("off".into(), "Off".into())] },
        default: || json!("shadow"),
    },
    Def {
        key: "acquire.uncached_route",
        section: "Acquisition",
        label: "Not on Premiumize yet",
        help: "Where a download goes when Premiumize doesn't already have it. Premiumize: it fetches it in the cloud first, then Matinee downloads it from there (as rdtclient did; qBittorrent only if Premiumize refuses it). qBittorrent: straight to qBittorrent over the VPN. Releases Premiumize already has always go to Premiumize.",
        kind: || SettingKind::Choice { options: vec![("premiumize".into(), "Premiumize".into()), ("qbittorrent".into(), "qBittorrent".into())] },
        default: || json!("premiumize"),
    },
    Def {
        key: "acquire.movie_mode",
        section: "Acquisition",
        label: "Movies",
        help: "Shadow: Matinee decides what it would download and compares with Radarr, but downloads nothing. Matinee: it downloads itself (only once Radarr is switched off). Off: it doesn't look.",
        kind: || SettingKind::Choice { options: vec![("shadow".into(), "Shadow (compare with Radarr)".into()), ("matinee".into(), "Matinee downloads".into()), ("off".into(), "Off".into())] },
        default: || json!("shadow"),
    },
    Def {
        key: "acquire.sports_mode",
        section: "Acquisition",
        label: "Sports",
        help: "Shadow: compare with Sportarr; Matinee: download itself (once Sportarr is off); Off: don't look.",
        kind: || SettingKind::Choice { options: vec![("shadow".into(), "Shadow (compare with Sportarr)".into()), ("matinee".into(), "Matinee downloads".into()), ("off".into(), "Off".into())] },
        default: || json!("shadow"),
    },
    Def {
        key: "acquire.rss_minutes",
        section: "Acquisition",
        label: "Check for new releases every",
        help: "How often every indexer's newest releases are checked against what's wanted (Sonarr's RSS sync). 0 turns it off.",
        kind: || number(0, 120, "minutes"),
        default: || json!(15),
    },
    Def {
        key: "acquire.searches_per_hour",
        section: "Acquisition",
        label: "Searches an hour",
        help: "How many wanted episodes, seasons or movies are searched for each hour (missing first). Each is searched at most once a day; upgrades once a week.",
        kind: || number(0, 200, "an hour"),
        default: || json!(6),
    },
    Def {
        key: "metadata.skyhook_url",
        section: "Metadata",
        label: "Show details",
        help: "Sonarr's metadata service (TVDB order, so episode numbers match the library).",
        kind: || SettingKind::Text,
        default: || json!("https://skyhook.sonarr.tv"),
    },
    Def {
        key: "metadata.radarr_url",
        section: "Metadata",
        label: "Movie details",
        help: "Radarr's metadata service (TMDB).",
        kind: || SettingKind::Text,
        default: || json!("https://api.radarr.video"),
    },
    Def {
        key: "metadata.sports_url",
        section: "Metadata",
        label: "Sports events",
        help: "Sportarr's event service (sportarr.net): leagues, events and their dates, with the same event ids Sportarr writes in file names.",
        kind: || SettingKind::Text,
        default: || json!("https://sportarr.net"),
    },
    Def {
        key: "metadata.espn_url",
        section: "Metadata",
        label: "Sports events (second source)",
        help: "ESPN's public scoreboard: fills in events sportarr.net doesn't list yet, or all of them while sportarr.net is down. An event found there takes sportarr.net's id once sportarr.net lists it. Leave empty to use sportarr.net alone.",
        kind: || SettingKind::Text,
        default: || json!("https://site.api.espn.com"),
    },
    Def {
        key: "indexers.flaresolverr_url",
        section: "Indexers",
        label: "FlareSolverr",
        help: "Address of FlareSolverr, which gets past Cloudflare checks. Empty: don't use it.",
        kind: || SettingKind::Text,
        default: || json!("http://flaresolverr:8191"),
    },
    Def {
        key: "indexers.flaresolverr_tags",
        section: "Indexers",
        label: "FlareSolverr only for tags",
        help: "Use FlareSolverr only for indexers with one of these tags, one per line. Empty: any indexer behind a Cloudflare check.",
        kind: || SettingKind::List,
        default: || json!([]),
    },
    Def {
        key: "indexers.flaresolverr_timeout",
        section: "Indexers",
        label: "FlareSolverr wait",
        help: "How long FlareSolverr may take to get past a check.",
        kind: || number(10, 180, "seconds"),
        default: || json!(60),
    },
    Def {
        key: "indexers.feed_base",
        section: "Indexers",
        label: "Address other apps use",
        help: "How Sonarr, Radarr and Sportarr reach Matinee's Torznab feeds (inside Docker: http://matinee:8797).",
        kind: || SettingKind::Text,
        default: || json!("http://matinee:8797"),
    },
    Def {
        key: "premiumize.api_key",
        section: "Premiumize",
        label: "API key",
        help: "From premiumize.me › Account. Leave empty to use the one the server was started with.",
        kind: || SettingKind::Secret,
        default: || json!(env_or("MATINEE_PREMIUMIZE_API_KEY", "")),
    },
    Def {
        key: "downloads.debrid_dir",
        section: "Downloads",
        label: "Premiumize downloads go to",
        help: "Inside it, a folder per category and per download (the same layout rdtclient used).",
        kind: || SettingKind::Text,
        default: || json!("/mnt/stuff/Downloads/debrid-premiumize"),
    },
    Def {
        key: "downloads.exclude_regex",
        section: "Downloads",
        label: "Never download files matching",
        help: "A regular expression for file names Matinee skips in Premiumize downloads (programs that could be malware).",
        kind: || SettingKind::Text,
        default: || json!(r"(?i)\.(exe|com|msi|bat|cmd|scr|pif|vbs|vbe|js|jse|wsf|ps1|jar|lnk|apk|dll|hta|cpl)$"),
    },
    Def {
        key: "downloads.min_file_mb",
        section: "Downloads",
        label: "Skip files smaller than",
        help: "0 keeps everything (subtitles and .nfo files are small).",
        kind: || number(0, 100000, "MB"),
        default: || json!(0),
    },
    Def {
        key: "downloads.debrid_parallel",
        section: "Downloads",
        label: "Premiumize downloads at once",
        help: "How many finished transfers are copied to the drive at the same time.",
        kind: || number(1, 10, "downloads"),
        default: || json!(2),
    },
    Def {
        key: "downloads.debrid_retries",
        section: "Downloads",
        label: "Retry failed Premiumize transfers",
        help: "How many times to ask Premiumize again before giving up on a release.",
        kind: || number(0, 10, "times"),
        default: || json!(2),
    },
    Def {
        key: "downloads.debrid_lifetime_hours",
        section: "Downloads",
        label: "Give up on uncached transfers after",
        help: "Rare releases can take Premiumize hours to fetch from the swarm.",
        kind: || number(1, 720, "hours"),
        default: || json!(24),
    },
    Def {
        key: "downloads.debrid_cleanup_minutes",
        section: "Downloads",
        label: "Remove the Premiumize copy after downloading",
        help: "Minutes to wait after the files are on the drive (time for the library to import them).",
        kind: || number(0, 10080, "minutes"),
        default: || json!(60),
    },
    Def {
        key: "downloads.windows",
        section: "Downloads",
        label: "Download windows",
        help: "When downloads run at full speed, one per line, e.g. \"Mon-Fri 01:00-07:00\" or \"Daily 00:00-24:00\". Empty: always full speed.",
        kind: || SettingKind::List,
        default: || json!([]),
    },
    Def {
        key: "downloads.outside_window",
        section: "Downloads",
        label: "Outside the windows",
        help: "Slow uses qBittorrent's alternative limits and the slow Premiumize limit.",
        kind: || SettingKind::Choice { options: vec![("slow".into(), "Download slowly".into()), ("pause".into(), "Pause Premiumize downloads".into())] },
        default: || json!("slow"),
    },
    Def {
        key: "downloads.debrid_speed_kib",
        section: "Downloads",
        label: "Premiumize download limit",
        help: "0 for no limit.",
        kind: || number(0, 10_000_000, "KiB/s"),
        default: || json!(0),
    },
    Def {
        key: "downloads.debrid_slow_kib",
        section: "Downloads",
        label: "Premiumize slow limit",
        help: "Used outside the download windows and when set to slow.",
        kind: || number(1, 10_000_000, "KiB/s"),
        default: || json!(2048),
    },
    Def {
        key: "library.sonarr_url",
        section: "Library import",
        label: "Sonarr address",
        help: "Where Matinee reads the Sonarr library from, until Matinee takes over acquisition (phase 7). Empty: don't import.",
        kind: || SettingKind::Text,
        default: || json!("http://sonarr:8989"),
    },
    Def {
        key: "library.sonarr_config",
        section: "Library import",
        label: "Sonarr config file",
        help: "Sonarr's config.xml (for its API key), mounted read-only into Matinee.",
        kind: || SettingKind::Text,
        default: || json!("/arr/sonarr.xml"),
    },
    Def {
        key: "library.radarr_url",
        section: "Library import",
        label: "Radarr address",
        help: "Where Matinee reads the Radarr library from, until Matinee takes over acquisition (phase 7). Empty: don't import.",
        kind: || SettingKind::Text,
        default: || json!("http://radarr:7878"),
    },
    Def {
        key: "library.radarr_config",
        section: "Library import",
        label: "Radarr config file",
        help: "Radarr's config.xml (for its API key), mounted read-only into Matinee.",
        kind: || SettingKind::Text,
        default: || json!("/arr/radarr.xml"),
    },
    Def {
        key: "library.sportarr_url",
        section: "Library import",
        label: "Sportarr address",
        help: "Where Matinee reads the Sportarr library from, until Matinee takes over acquisition (phase 7). Empty: don't import.",
        kind: || SettingKind::Text,
        default: || json!("http://sportarr:1867"),
    },
    Def {
        key: "library.sportarr_config",
        section: "Library import",
        label: "Sportarr config file",
        help: "Sportarr's config.xml (for its API key), mounted read-only into Matinee.",
        kind: || SettingKind::Text,
        default: || json!("/arr/sportarr.xml"),
    },
    Def {
        key: "library.jellyfin_url",
        section: "Library import",
        label: "Jellyfin address",
        help: "Cast, collections and everyone's watched state come from here (matched by user name). Empty: Jellyfin is retired; its database (below) still gives the watched state.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "library.jellyfin_db",
        section: "Library import",
        label: "Jellyfin's database",
        help: "Jellyfin's jellyfin.db, mounted read-only: watched marks and resume points from before Matinee, copied to accounts with the same user name where Matinee has none, and what clean-up counts as watched.",
        kind: || SettingKind::Text,
        default: || json!("/arr/jellyfin/jellyfin.db"),
    },
    Def {
        key: "library.jellyfin_metadata",
        section: "Library import",
        label: "Jellyfin's pictures folder",
        help: "Jellyfin's metadata folder, mounted read-only: the cast photos it downloaded, shown on title pages now that Jellyfin is retired.",
        kind: || SettingKind::Text,
        default: || json!("/arr/jellyfin-metadata"),
    },
    Def {
        key: "library.jellyfin_username",
        section: "Library import",
        label: "Jellyfin user name",
        help: "An administrator account, so every person's watch state can be read.",
        kind: || SettingKind::Text,
        default: || json!(env_or("MATINEE_JELLYFIN_USERNAME", "admin")),
    },
    Def {
        key: "library.jellyfin_password",
        section: "Library import",
        label: "Jellyfin password",
        help: "Leave empty to use the one the server was started with.",
        kind: || SettingKind::Secret,
        default: || json!(env_or("MATINEE_JELLYFIN_PASSWORD", "")),
    },
    Def {
        key: "library.path_map",
        section: "Library import",
        label: "Path mapping",
        help: "How the other apps' paths look inside Matinee, one per line: their path => Matinee's path. qBittorrent's are here too (for streaming torrents).",
        kind: || SettingKind::List,
        default: || json!(["/data => /mnt/stuff", "/downloads => /mnt/stuff/Downloads"]),
    },
    Def {
        key: "library.stremio_storage",
        section: "Library import",
        label: "Stremio data folder",
        help: "Stremio's storage folder, mounted read-only. Its library becomes Favorites and its watch progress carries over. Empty: don't import.",
        kind: || SettingKind::Text,
        default: || json!("/stremio"),
    },
    Def {
        key: "library.stremio_user",
        section: "Library import",
        label: "Whose Stremio it is",
        help: "The Matinee user name that gets Stremio's favorites and progress. Empty: the owner.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "library.roots",
        section: "Library",
        label: "Library folders",
        help: "Folders scanned for video files.",
        kind: || SettingKind::List,
        default: || json!(["/mnt/stuff/Media/TV", "/mnt/stuff/Media/Movies", "/mnt/stuff/Media/Sports"]),
    },
    Def {
        key: "tmdb.api_key",
        section: "Library",
        label: "TMDB API key",
        help: "Optional, free from themoviedb.org › Settings › API. With it title pages show the full cast with photos, who made it and where it streams (Netflix, Prime Video...), and Discover shows real trending, upcoming and new shows; without it Discover uses Stremio's Cinemeta catalog.",
        kind: || SettingKind::Secret,
        default: || json!(env_or("MATINEE_TMDB_API_KEY", "")),
    },
    Def {
        key: "omdb.api_key",
        section: "Library",
        label: "OMDb API key",
        help: "Optional, free from omdbapi.com (1,000 a day). With it title pages show Rotten Tomatoes and Metacritic scores beside IMDb's.",
        kind: || SettingKind::Secret,
        default: || json!(""),
    },
    Def {
        key: "metadata.region",
        section: "Library",
        label: "Where-to-watch country",
        help: "Two-letter country code for \"Where to watch\" on title pages (Netflix, Prime Video...): US, GB, CA... Needs the TMDB API key.",
        kind: || SettingKind::Text,
        default: || json!("US"),
    },
    Def {
        key: "logs.level",
        section: "Logs",
        label: "Log detail",
        help: "How much the server writes to its log. More detail helps track down problems.",
        kind: || SettingKind::Choice {
            options: vec![
                ("warn".into(), "Problems only".into()),
                ("info".into(), "Normal".into()),
                ("debug".into(), "Detailed".into()),
                ("trace".into(), "Everything".into()),
            ],
        },
        default: || json!("info"),
    },
    Def {
        key: "cleanup.enabled",
        section: "Clean-up",
        label: "Clean up watched files",
        help: "Every hour, delete files that have been watched, are at least the minimum age, and whose download has seeded enough. Titles set to Keep are never touched.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "cleanup.every_minutes",
        section: "Clean-up",
        label: "Check every",
        help: "How often the clean-up looks for files to delete and checks free space.",
        kind: || number(5, 1440, "minutes"),
        default: || json!(60),
    },
    Def {
        key: "cleanup.dry_run",
        section: "Clean-up",
        label: "Practice run",
        help: "On: the Clean-up page shows what would be deleted, and nothing is. Turn it off to delete for real.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "cleanup.watched_by",
        section: "Clean-up",
        label: "Whose watching counts",
        help: "The Jellyfin user whose \"played\" marks count as watched (what the janitor used). Empty: the Jellyfin user under Library import.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "cleanup.min_age_days",
        section: "Clean-up",
        label: "Keep files at least",
        help: "A watched file stays this long after it arrived, and its download must be this old too.",
        kind: || number(0, 365, "days"),
        default: || json!(14),
    },
    Def {
        key: "cleanup.min_ratio",
        section: "Clean-up",
        label: "Seed ratio before deleting",
        help: "A torrent from qBittorrent must have uploaded this many times its size first (2.0 = twice). Debrid downloads don't need to seed.",
        kind: || SettingKind::Text,
        default: || json!("2.0"),
    },
    Def {
        key: "cleanup.movies",
        section: "Clean-up",
        label: "Clean up movies",
        help: "Watched movies go too. Movies are never deleted to free space, watched or not.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "cleanup.shows",
        section: "Clean-up",
        label: "Clean up shows",
        help: "Watched episodes go, one file at a time. The show stays; the episode is unmonitored so it isn't downloaded again.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "cleanup.sports",
        section: "Clean-up",
        label: "Clean up sports",
        help: "Watched event files go, one card part at a time; only that part stops being downloaded.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "cleanup.require_ended",
        section: "Clean-up",
        label: "Only shows that have ended",
        help: "On: episodes of shows still airing are kept even when watched.",
        kind: || SettingKind::Toggle,
        default: || json!(false),
    },
    Def {
        key: "cleanup.emergency",
        section: "Clean-up",
        label: "Free space when the drive is nearly full",
        help: "Below the free-space floor, delete TV and sports files one at a time (watched first, oldest first) until there's room again. Movies and Keep titles are never touched.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "cleanup.min_free_percent",
        section: "Clean-up",
        label: "Free-space floor",
        help: "How much of the media drive to keep free. Matinee also won't start a download that would go below it.",
        kind: || number(1, 50, "%"),
        default: || json!(10),
    },
    Def {
        key: "cleanup.emergency_unwatched",
        section: "Clean-up",
        label: "Unwatched episodes may go when space runs out",
        help: "When the drive is nearly full and the watched files aren't enough, unwatched TV episodes go too (oldest first). Unwatched sports never do.",
        kind: || SettingKind::Toggle,
        default: || json!(true),
    },
    Def {
        key: "cleanup.recycle_bin",
        section: "Clean-up",
        label: "Recycle bin folder",
        help: "Deleted and replaced files are moved here first, so they can be put back. Use a folder on the media drive. Empty: delete straight away. Low-space clean-up always deletes.",
        kind: || SettingKind::Text,
        default: || json!(""),
    },
    Def {
        key: "cleanup.recycle_days",
        section: "Clean-up",
        label: "Empty the recycle bin after",
        help: "Files older than this are deleted from the recycle bin.",
        kind: || number(1, 365, "days"),
        default: || json!(7),
    },
    Def {
        key: "cleanup.categories_movies",
        section: "Clean-up",
        label: "Download categories for movies",
        help: "A movie's download is only removed when it's in one of these qBittorrent/debrid categories, so anything you added by hand is never touched. One per line.",
        kind: || SettingKind::List,
        default: || json!(["radarr", "matinee-movies"]),
    },
    Def {
        key: "cleanup.categories_shows",
        section: "Clean-up",
        label: "Download categories for shows",
        help: "Same, for episodes. One per line.",
        kind: || SettingKind::List,
        default: || json!(["sonarr", "matinee-tv"]),
    },
    Def {
        key: "cleanup.categories_sports",
        section: "Clean-up",
        label: "Download categories for sports",
        help: "Same, for sports events. One per line.",
        kind: || SettingKind::List,
        default: || json!(["sportarr", "matinee-sports"]),
    },
    Def {
        key: "cleanup.legacy_dir",
        section: "Clean-up",
        label: "Old apps' data folder",
        help: "Where Sonarr, Radarr, Sportarr and RDTClient's databases are mounted (read-only), for which download each old file came from and their \"keep\" tags.",
        kind: || SettingKind::Text,
        default: || json!("/arr"),
    },
];

fn env_or(name: &str, fallback: &str) -> String {
    std::env::var(name).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| fallback.to_owned())
}

fn def(key: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.key == key)
}

/// Checks `value` fits the setting; returns it normalised.
fn validate(def: &Def, value: Value) -> Result<Value, String> {
    match (def.kind)() {
        SettingKind::Text => match value {
            Value::String(s) => Ok(Value::String(s.trim().to_owned())),
            _ => Err(format!("{}: expected text", def.label)),
        },
        SettingKind::Number { min, max, unit } => {
            let n = value.as_i64().ok_or_else(|| format!("{}: expected a whole number", def.label))?;
            if n < min || n > max {
                return Err(format!("{}: between {min} and {max} {unit}", def.label));
            }
            Ok(json!(n))
        }
        SettingKind::Toggle => value.as_bool().map(Value::Bool).ok_or_else(|| format!("{}: expected on or off", def.label)),
        SettingKind::Choice { options } => match value.as_str() {
            Some(s) if options.iter().any(|(v, _)| v == s) => Ok(value),
            _ => Err(format!("{}: not one of the choices", def.label)),
        },
        SettingKind::Secret => match value {
            Value::String(s) => Ok(Value::String(s.trim().to_owned())),
            _ => Err(format!("{}: expected text", def.label)),
        },
        SettingKind::List => {
            let items: Vec<String> = match value {
                Value::Array(a) => a.into_iter().filter_map(|v| v.as_str().map(|s| s.trim().to_owned())).collect(),
                Value::String(s) => s.lines().map(|l| l.trim().to_owned()).collect(),
                _ => return Err(format!("{}: expected a list", def.label)),
            };
            Ok(json!(items.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>()))
        }
    }
}

/// Current values, cached in memory; changes go to the database and the cache.
#[derive(Clone, Default)]
pub struct Settings {
    overrides: Arc<RwLock<HashMap<String, Value>>>,
}

impl Settings {
    pub async fn load(db: &SqlitePool) -> anyhow::Result<Settings> {
        let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings").fetch_all(db).await?;
        let mut map = HashMap::new();
        for (key, value) in rows {
            // A setting that was removed or whose stored value no longer fits falls back to the default.
            if let (Some(d), Ok(v)) = (def(&key), serde_json::from_str(&value))
                && let Ok(v) = validate(d, v)
            {
                map.insert(key, v);
            }
        }
        Ok(Settings { overrides: Arc::new(RwLock::new(map)) })
    }

    pub fn get(&self, key: &str) -> Value {
        if let Some(v) = self.overrides.read().unwrap().get(key) {
            return v.clone();
        }
        def(key).map(|d| (d.default)()).unwrap_or(Value::Null)
    }

    pub fn text(&self, key: &str) -> String {
        self.get(key).as_str().unwrap_or_default().to_owned()
    }

    pub fn bool(&self, key: &str) -> bool {
        self.get(key).as_bool().unwrap_or(false)
    }

    pub fn number(&self, key: &str) -> i64 {
        self.get(key).as_i64().unwrap_or_default()
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        self.get(key)
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    }

    pub fn all(&self) -> Vec<Setting> {
        DEFS.iter()
            .map(|d| Setting {
                key: d.key.into(),
                section: d.section.into(),
                label: d.label.into(),
                help: d.help.into(),
                kind: (d.kind)(),
                default: if matches!((d.kind)(), SettingKind::Secret) { json!("") } else { (d.default)() },
                value: match (d.kind)() {
                    SettingKind::Secret => json!(if self.text(d.key).is_empty() { "" } else { "set" }),
                    _ => self.get(d.key),
                },
            })
            .collect()
    }

    /// Validates every change first, then stores them all. Returns the keys that changed.
    pub async fn update(&self, db: &SqlitePool, update: SettingsUpdate, by: impl Into<Option<i64>>) -> Result<Vec<String>, String> {
        let by: Option<i64> = by.into();
        let mut clean = Vec::new();
        for (key, value) in update {
            let d = def(&key).ok_or_else(|| format!("Unknown setting {key}"))?;
            let value = if value.is_null() { None } else { Some(validate(d, value)?) };
            // An empty secret means "use the server's own".
            let value = value.filter(|v| !(matches!((d.kind)(), SettingKind::Secret) && v.as_str() == Some("")));
            clean.push((d, value));
        }
        let now = Utc::now().to_rfc3339();
        let mut changed = Vec::new();
        for (d, value) in clean {
            let before = self.get(d.key);
            let result = match &value {
                // Storing the default is the same as not storing anything.
                Some(v) if *v != (d.default)() => sqlx::query(
                    "INSERT INTO settings (key, value, updated_at, updated_by) VALUES (?, ?, ?, ?)
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at, updated_by = excluded.updated_by",
                )
                .bind(d.key)
                .bind(v.to_string())
                .bind(&now)
                .bind(by)
                .execute(db)
                .await,
                _ => sqlx::query("DELETE FROM settings WHERE key = ?").bind(d.key).execute(db).await,
            };
            result.map_err(|e| format!("saving {}: {e}", d.label))?;
            {
                let mut map = self.overrides.write().unwrap();
                match value {
                    Some(v) if v != (d.default)() => map.insert(d.key.to_owned(), v),
                    _ => map.remove(d.key),
                };
            }
            if self.get(d.key) != before {
                changed.push(d.key.to_owned());
            }
        }
        Ok(changed)
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/settings", get(list).patch(update))
}

async fn list(State(state): State<AppState>, _owner: Owner) -> Json<Vec<Setting>> {
    Json(state.settings.all())
}

async fn update(
    State(state): State<AppState>,
    Owner(owner): Owner,
    Json(update): Json<SettingsUpdate>,
) -> AppResult<Json<Vec<Setting>>> {
    let changed = state.settings.update(&state.db, update, owner.id).await.map_err(bad)?;
    if !changed.is_empty() {
        let labels: Vec<&str> = changed.iter().filter_map(|k| def(k)).map(|d| d.label).collect();
        state
            .events
            .emit(EventInput::new("settings.changed", Level::Info, "settings", format!("Changed {}", labels.join(", ")))
                .by(owner.id)
                .data(json!({ "keys": changed })))
            .await;
        state.on_settings_changed(&changed);
    }
    Ok(Json(state.settings.all()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_is_valid() {
        for d in DEFS {
            assert_eq!(validate(d, (d.default)()), Ok((d.default)()), "{}", d.key);
        }
    }

    #[test]
    fn numbers_are_bounded_and_lists_split() {
        let keep = def("backup.keep").unwrap();
        assert!(validate(keep, json!(0)).is_err());
        assert!(validate(keep, json!("3")).is_err());
        assert_eq!(validate(keep, json!(3)), Ok(json!(3)));
        let containers = def("health.containers").unwrap();
        assert_eq!(validate(containers, json!(" a \n\nb ")), Ok(json!(["a", "b"])));
        let level = def("logs.level").unwrap();
        assert!(validate(level, json!("loud")).is_err());
    }
}
