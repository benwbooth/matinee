# Jellyfin (server + Jellyfin Web 10.11, plugins, Jellyfin Desktop)

Jellyfin is a self-hosted media server (C#/.NET). It scans local folders into typed libraries, fetches metadata and artwork, keeps per-user watch state, and serves media to clients by direct play, remux, or ffmpeg transcode (HLS), with hardware acceleration. Jellyfin Web is the browser client and admin dashboard. 10.11 (Oct 2025) moved the library database to EF Core, added built-in backups, per-library media-segment providers, a startup/migration UI, storage info on the dashboard, and deprecated built-in TLS. In this household it runs as `lscr.io/linuxserver/jellyfin` (pinned to the plugin ABI), with `/dev/dri` passed through (AMD VAAPI), libraries TV/Movies/Sports (deliberately **no music library**), and three plugins installed by `jellyfin-plugin-bootstrap`: **Jellyfin Enhanced**, **File Transformation**, and the **Sportarr** metadata plugin. Sonarr/Radarr/Sportarr tell it to refresh libraries after imports. Seerr logs in with Jellyfin users. media-janitor reads Jellyfin watched state and active streams. The desktop client is **Jellyfin Desktop 2.0** (renamed Jellyfin Media Player), locally patched with an "Auto Crop Now" aspect action.

Sources: jellyfin.org/docs and the 10.11.0 release post, the Jellyfin Enhanced README, the File Transformation README, the Sportarr `agents/jellyfin` README, the intro-skipper wiki, jellyfin-desktop releases, and the local `~/src/home-services` config. Items marked "(unsure)" were not confirmed against 10.11 docs.

Relevance key: **Must** = needed to replace Jellyfin for this household; **Should**; **Later**; **Skip** (with reason).

---

## Libraries: types and folder layout

| Feature | What it does | Matinee relevance |
|---|---|---|
| Content types: Movies, Shows, Music, Music Videos, Home Videos & Photos, Books, Mixed (legacy) | Each library has a type that drives the parser and the UI | **Must** for Movies/Shows/Sports(shows). Music/Books/Photos **Skip** (no music library by decision; not used) |
| Multiple folders per library | One library spans several paths | **Should** (one path each today, cheap to support) |
| Library display name, icon order, per-user library order | Naming and order in nav and home | **Should** |
| Movie naming: `Title (Year)/Title (Year).ext`, `[tmdbid-…]`/`[imdbid-…]` hints in folder names | Matching and disambiguation | **Must**; Matinee's importer writes names, the scanner must read the ID hints too |
| Show naming: `Show/Season NN/SxxEyy`, specials in `Season 00`, multi-episode `S01E01-E02`, absolute numbering, date-based episodes | Episode identification | **Must** (merge with Sonarr naming/parser) |
| Multiple versions (`Movie - 1080p.mkv`, `Movie - 2160p.mkv`) + manual "Group versions" / "Split versions" | One item with a version picker | **Must**; maps to "files hang off one title" |
| Multi-part files (`cd1`, `part1`, `pt1`) stacked as one item | Plays parts in sequence | **Should**; Sportarr uses `ptN` for fight-card parts (those are separate episodes, not stacks) |
| Extras: trailers, featurettes, behind the scenes, deleted scenes, interviews, scenes, shorts, samples (folder or `-suffix` naming) | Shown under "Special features" | **Should**; ignore `sample` files at import (merge with Radarr extras import) |
| Theme songs / theme videos (`theme.mp3`, `backdrops/`) | Played in the background on detail pages | **Skip** (not used, noise) |
| Local artwork (`poster.jpg`, `fanart.jpg`, `folder.jpg`, `banner`, `logo`, `clearart`, `thumb`, season posters) | Used before online artwork | **Should** |
| External subtitles beside media (`name.en.forced.sdh.srt`, `.ass`, `.vtt`, `.sup`, `.sub/.idx`) with language/forced/SDH/default flags | Picked up as tracks | **Must** (merge with Bazarr output naming) |
| External audio tracks beside media | Extra audio tracks | **Later** |
| DVD/Blu-ray folders and ISO | Folder rips playable as one item | **Skip** (no disc rips in this stack, unsure) |
| `.strm` files (URL in a text file) | Library item that plays a remote URL | **Skip** as a file format, but the idea (library item with a remote source) is core to Matinee's Stream mode |
| `.ignore` files / ignore patterns | Exclude folders from scans | **Should** (exclude `Downloads/`, partials, samples) |
| 3D formats (`.3d.hsbs` etc.) | 3D tagging | **Skip** (no 3D content) |
| "Automatically merge series spread across multiple folders" | One series from several paths | **Later** |
| "Display specials within seasons they aired in" | Interleaves S00 episodes by airs-before/after data | **Should** |
| Season zero display name | Renames "Specials" | **Later** |
| Missing episodes (shows unaired/missing as placeholders, per-user "Display missing episodes") | Gaps visible in a season | **Must** ✅; in Matinee every catalog episode exists without a file, and the UI shows on-disk / streamable / upcoming |
| Shows grouped into collections when browsing (10.11) | Collection grouping in a Shows library | **Later** |
| "Group movies into collections" (library display setting) | Hides collection members behind the box set | **Should** |
| Library "Exclude from…" / hide library from home or "Latest" per user | Per-user home filtering | **Should** (merge with home rows) |

## Library scanning and monitoring

| Feature | What it does | Matinee relevance |
|---|---|---|
| Real-time monitoring (filesystem watcher) | Picks up new files without a full scan | **Must** (inotify in design) |
| "Scan Media Library" scheduled task + "Scan all libraries" button + per-library scan | Full or incremental scan | **Must** ✅ |
| Refresh metadata modes: scan for new/updated files, search for missing metadata, replace all metadata, replace existing images, replace existing trickplay images | Per item or library | **Must** (per-title "Refresh" with modes) |
| Remote refresh via API (`/Library/Refresh`, `/Library/Media/Updated` used by the Arr "Jellyfin" connection) | Arr apps notify after import | **Must** internally (import calls the library directly); no external endpoint needed after cutover. During migration Matinee's importer could still ping Jellyfin (shadow mode) |
| Library scan fanout concurrency, parallel image encoding limit (Dashboard > General) | Scan performance tuning | **Later** |
| Prune chapters/trickplay/extracted subtitles/attachments when a media file is replaced (10.11) | Derived data regenerated on upgrade | **Must**; a quality upgrade must drop and rebuild derived data (merge with Radarr/Sonarr upgrade import) |
| Media probing (ffprobe): streams, codecs, HDR type (HDR10, HDR10+, DoVi profile, HLG), bitrate, channels, languages, chapters, attachments (fonts) | MediaInfo shown per item; drives play decisions | **Must** |
| Keyframe extraction (plugin "Keyframe Extractor"; unsure if core in 10.11) | Accurate HLS segment boundaries for remux | **Later** |
| "Prefer embedded titles over filenames", "Enable embedded episode infos", "Enable embedded extras titles" | Use container tags | **Later** |
| Automatically refresh metadata from the internet (never / N days) | Periodic re-fetch | **Must** (TBA titles, new artwork; merge with janitor's TBA refresh) |
| Inconsistent-identity repair (janitor recursively refreshes series whose children kept an old ID) | Local workaround for Sportarr metadata drift | **Must** to avoid: Matinee's single catalog ID per title removes the cause |

## Metadata providers, artwork, NFO

| Feature | What it does | Matinee relevance |
|---|---|---|
| TheMovieDb (built in): movies, shows, seasons, episodes, people, collections, artwork, certifications | Main provider | **Must** |
| OMDb (built in, key) | IMDb ratings, plots | **Later** (ratings row) |
| TheTVDB (plugin) | Alternate episode ordering | **Should** (fallback ordering in design) |
| TVmaze, AniDB/AniList/Kitsu, Fanart.tv, Studio Images, TMDb Box Sets (plugins) | Extra providers | Fanart.tv **Later** (logos/clearart); anime providers **Skip** (no anime need stated) |
| Sportarr metadata plugin (league/season/event metadata, posters, banners, fanart, air dates, year seasons, `ptN` multi-part events, `sportarr-ev-…` ID in filename, API URL, image cache hours, debug logging) | Sports libraries as Shows | **Must** ✅; Matinee does this natively (TheSportsDB per design); keep `{League}/Season {Year}/{League} - S{Year}E{N} - {Title}` layout so existing files match; event ID in filename |
| Provider order and enable per library and per item type (series, season, episode, movie, people) for metadata and images separately | Fallback chain | **Should** (fixed chain per type is enough) |
| Preferred metadata language and country per library (server default too) | Titles, overviews, certifications in that locale | **Must** (US certifications drive kid rules) |
| Image fetchers per type: Primary, Backdrop, Logo, Thumb, Banner, Art, Disc; max backdrops; min backdrop width | Artwork selection | **Must** for poster/backdrop/logo/thumb; others **Skip** |
| Screen Grabber / embedded image extractor | Episode thumbnails from video when no online image | **Should** |
| "Save artwork into media folders" | Writes images next to media | **Skip** (server-side cache in design) |
| NFO reader (Kodi format) | Reads local `.nfo` metadata | **Should** (import existing NFOs written by Sonarr/Radarr if any) |
| NFO saver + NFO settings: user for watch data, release date format, save image paths, path substitution, copy extrafanart | Writes NFOs for other apps | **Skip** (no Kodi; Matinee DB is source of truth) |
| Identify (manual match by search or provider ID) | Fix mismatches | **Must** (merge with Sonarr/Radarr "edit series"/"fix match", JE's "fix mismatched series") |
| Metadata editor: title, sort title, original title, overview, dates, tagline, community/critic rating, **official rating and custom rating**, genres, tags, studios, people (with roles, guest-star roles 10.11), external IDs, display order, "lock this item", per-field locks | Manual edits that survive refresh | **Must** for official/custom rating (kid rules), tags, lock; others **Should** |
| Image editor: browse remote images per type, upload, delete | Pick posters | **Should** |
| People: cast/crew pages, person images, "Refresh people" task | Actor pages with filmography | **Should** |
| Genres, studios/networks, years browsing | Facet pages | **Should** |
| External links (IMDb, TMDB, TVDB, Trakt) on detail pages (10.11 external URL provider interface) | Outbound links | **Should** |
| Lyrics providers / word-timed lyrics (10.11) | Music | **Skip** (no music) |
| Music metadata (MusicBrainz, TheAudioDB), audio normalization (LUFS scan) | Music | **Skip** (no music) |
| Chapter metadata: embedded chapters, dummy chapters every N minutes when none, chapter images ("Extract chapter images", during scan or task, resolution) | Chapter list with thumbnails | **Should** (chapters list; thumbnails come from trickplay) |

## Media segments and Intro Skipper plugin

| Feature | What it does | Matinee relevance |
|---|---|---|
| Media Segments API (10.10+): segment types Intro, Outro, Recap, Preview, Commercial, Unknown; providers configurable per library (10.11) | Stores skip ranges per item | **Must** (skip intro/credits; design lists chromaprint "later") |
| Web client per-segment-type action (user setting): show skip button / skip automatically / none (unsure of exact labels) | Per-user auto-skip | **Must** (per user, per type) |
| Intro Skipper: chromaprint audio fingerprint across a season, chapter-name regex detection (with SponsorBlock labels option), black-frame detection (credits, incl. low-saturation credit cards), silence boundary refinement | Detection methods | **Must**: chapter-name + chromaprint first, black-frame for credits **Should** |
| Intro Skipper detection windows: intro in first 25% or 10 min, 15 s–2 min; credits 15 s–5 min; previews/recaps/commercials 15 s–2 min; movies via chapters/black frames, 900 s credit window | Tunable analysis parameters | **Should** (defaults ported, settings page later) |
| Intro Skipper: per-library selection, analyze season zero / movies options, performance settings (threads, max parallelism), anime settings, track settings (unsure of exact fields) | Scope and tuning | **Should** |
| Intro Skipper: Timestamps view to edit segments and fingerprints; deleted auto segments stay suppressed; restore from dashboard | Manual correction | **Should** |
| Intro Skipper scheduled tasks (detect intros/credits, clear) | Background analysis | **Must** (as a Matinee job, scheduled in download window) |
| Skip-button hide timeout (needs File Transformation) | UI tweak | **Later** |
| "Next episode" countdown on credits (Outro segment → Up next prompt) | Binge flow | **Must** |
| EDL export | Not found in current docs (older versions had it, unsure) | **Skip** (mpv clients get segments from API) |

## Users, authentication, sessions

| Feature | What it does | Matinee relevance |
|---|---|---|
| Users with username/password; admin flag | Accounts | **Must** ✅ (Owner/Adult/Kid roles in design) |
| Profile image (avatar) | Shown on login screen and header | **Must** ✅ (profile picker) |
| Login screen user picker with avatars; "Hide from login screen" per user (then type username) | Shared-screen login | **Must** (profile picker + PIN) |
| Easy PIN / in-network passwordless login | Older versions only; removed in 10.x (unsure of version) | Profile PIN in design replaces it: **Must** |
| Forgot password: writes a PIN file to the server config dir, local network only; password reset provider per user | Recovery | **Should** (owner CLI reset is enough) |
| Authentication providers (default, LDAP plugin, SSO/OIDC plugin) per user | Pluggable auth | **Skip** (one household); passkeys in design instead |
| Quick Connect: server-wide enable; device shows a 6-char code; signed-in user authorizes it from Profile > Quick Connect | Sign in TVs/phones without typing | **Should** (useful for desktop client and guests; the Chromecast uses signed tokens instead) |
| Disable user (immediate logoff + block) | Suspend account | **Must** ✅ |
| Max failed login attempts → lockout until admin unlocks | Brute-force protection | **Must** (owner-level security) |
| Max active sessions per user | Limit concurrent devices | **Later** |
| Allow remote connections per user | LAN-only users | **Skip** (remote needs home VPN anyway) |
| Per-user library access (all or selected libraries), channel access, device access (all or selected devices) | Access control | **Must** for library access; device restriction **Later** |
| Allow media playback | Playback permission | **Must** (Guest/role) |
| Allow audio transcoding / video transcoding / remux ("playback that requires conversion without re-encoding") / force remote source transcoding | Per-user transcode permission | **Should** (simplify to one server-side policy) |
| Internet streaming bitrate limit per user | Cap remote bandwidth | **Should** (merge with per-user quality default) |
| Allow media deletion (all libraries or selected) | Delete from UI and disk | **Must** for Owner only; deletions must go through retention's safety checks (merge with janitor) |
| Allow collection management | Create/edit collections | **Should** |
| Allow subtitle management | Search/download/delete subtitles | **Should** (merge with Bazarr permissions) |
| Allow Live TV access / recording management | Live TV | **Skip** (no Live TV) |
| Allow remote control of other users / of shared devices | Session control | **Should** (parent can stop a kid's stream) |
| Allow media downloading | Original-file download from web | **Should** (merge with desktop offline sync permission) |
| SyncPlay access: create and join / join only / none | SyncPlay permission | **Later** |
| User's own password change; admin sets password | Password management | **Must** ✅ |
| Sessions/devices per user, sign out device | Device list | **Must** ✅ (design: device list with sign-out) |
| Per-user data: played state, play count, last played, resume position, favorites, likes/user rating | Watch state | **Must**; import from Jellyfin on first run (design §14) |
| Activity events per user (login, playback, failures) | Audit | **Must** (parent activity page) |
| API keys (Dashboard > API Keys): create named key, list, revoke | Automation access (Homepage, Seerr, Arr, janitor use one) | **Must** ✅ (Matinee API tokens for Hearth CLI, iCal, automation) |
| Deprecated legacy auth header forms (removal planned 10.12) | Compatibility | **Skip** |

## Parental controls (kids)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Maximum allowed parental rating per user (10.11 `ratingScore` with subscores) | Hides items above the rating | **Must** (auto-allow rule "max rating") |
| Block unrated items per type (Books, Channels, Live TV, Movies, Music, Trailers, Shows) | Unrated content hidden | **Must** (default deny for kids) |
| Allow items with tags (allow-list) | Kid sees only tagged items | **Must**; this is the closest Jellyfin has to "approved titles"; Matinee replaces it with per-kid approvals |
| Block items with tags | Deny-list | **Must** (merge with one tag system) |
| Access schedule: day(s) + time range when the user may sign in/play | Viewing hours | **Must** (design: viewing-hours schedule per kid); note screentime stays separate |
| Custom rating per item overrides official rating; rating inherited by episodes from series | Fix mis-rated titles | **Must** |
| Parental rating applied to search, home rows, Next Up, collections, people pages | Consistent hiding | **Must**; filtering must apply on every API path including search, calendar, Stremio add-on catalogs |
| Parental controls respected by Jellyfin Enhanced Seerr search (blocked tags) | Request search filtered for kids | **Must** (merge with Seerr family mode) |

## Home screen and browsing (Jellyfin Web)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Home sections (user-ordered, up to ~10 slots): My Media, My Media (small), Continue Watching, Continue Listening, Next Up, Live TV, Recently Added per library, None | Home layout | **Must**: Continue watching, Next Up, Recently added; plus Matinee's Coming this week and catalog rows |
| Next Up rules: max days since last watched, "enable rewatching in Next Up", use episode images in Next Up/Continue Watching | Up next tuning | **Must** (per-user Up next drives "keep next N") |
| Remove from Continue Watching / hide played from Latest (JE adds remove-from-CW keeping progress) | Home cleanup | **Must** |
| Library views: Movies (Movies, Suggestions, Trailers, Favorites, Collections, Genres), Shows (Shows, Suggestions, Latest, Upcoming, Genres, Networks, Episodes) | Tabs per library | **Should** (Upcoming = Matinee calendar) |
| Sort options: name, random, rating, community/critic rating, date added, date played, release date, runtime, play count, parental rating, folder; asc/desc | Sort | **Must** (common subset) |
| Filters: played, unplayed, resumable, favorites, likes, dislikes; features (subtitles, trailers, special features, theme song/video); video type (SD, HD, 4K, 3D); status (continuing/ended); genres, ratings, tags, years | Filter panel | **Must** (played/unplayed/favorites/genre/rating/resolution); rest **Should** |
| Alphabet picker, poster/thumb/banner/list view modes, library page size | Grid controls | **Should** |
| Search with suggestions across types (much faster in 10.11) | Global search | **Must**; Matinee searches catalog + library in one box (merge with Seerr search and JE's Seerr-in-search) |
| Item detail: backdrop, logo, overview, tagline, ratings, genres, studios, cast, media info (video/audio/sub tracks), versions picker, seasons/episodes list, special features, "More like this", external links, next/previous episode | Detail page | **Must** ✅ |
| Item actions: Play, Resume, Play from beginning, Shuffle, Play trailer, Instant mix, Play all from here, Mark played/unplayed (also season/series), Favorite, Add to collection, Add to playlist, Download, Copy stream URL, Edit metadata, Identify, Edit images, Edit subtitles, Refresh, Media info, Delete, Cast to device, SyncPlay | Context menu | **Must** for play/resume/mark/fav/playlist/delete/cast/refresh; **Should** for copy stream URL (handy for mpv) |
| Multi-select mode (bulk mark played, add to collection/playlist, group versions, delete, refresh) | Bulk actions | **Should** |
| Favorites page | Per user | **Must** |
| Suggestions / "Because you watched" | Recommendations | **Should** (Stremio/TMDB catalogs cover discovery) |
| Upcoming tab (TV) | Unaired episodes | **Must** (Calendar in design) |
| Cinema mode (trailers/intros before a movie) | Pre-roll | **Skip** (not wanted for family) |
| Screensaver (backdrop/logo), backdrops, theme songs/videos, details banner, blurhash placeholders, fast fade | Cosmetic display settings | blurhash/placeholders **Should**; rest **Skip** |
| Display mode: Auto / Desktop / Mobile / TV layout per device | Layout | **Must** (design: auto by width + manual switch) |
| Experimental layout (new nav, filters) | Alternate UI | **Skip** |
| Themes (dark, light, apple TV, blue radiance, purple haze, wmc), dashboard theme | Theming | **Should** (light/dark) |
| Display language, date/time locale | i18n | **Later** (English household) |
| Custom CSS (user-level and server branding), "disable server custom CSS" | Styling | **Skip** |
| Branding: login disclaimer, splash screen image (10.11), extended disclaimers | Login page | **Later** |
| Keyboard shortcuts (space, k, f, m, arrows, n/p next/prev, shift+arrows) | Player and nav keys | **Must** in web ✅ and desktop (house rule: searchable shortcuts) |

## Collections and playlists

| Feature | What it does | Matinee relevance |
|---|---|---|
| Collections (box sets) created manually; Collections library | Groups of movies/series | **Must** (kid rule "specific collections" in design) |
| Automatic movie collections from TMDB collection data (library option "Automatically add movies to collections", min 2 items) | Franchise collections | **Must** (catalog-level, include not-yet-owned films) |
| Collection management permission | Who may edit | **Should** |
| "Clean collections and playlists" task (removes dead entries) | Hygiene | **Should** (automatic in Matinee's DB) |
| Playlists: per user, add/remove/reorder, play/shuffle; 10.9+ sharing with users, public playlists, editor permissions | Ordered lists | **Should** (family movie-night lists) |
| Watchlist | Not native in Jellyfin (JE syncs Seerr watchlist; favorites used instead) | **Must** in Matinee as Follow/Request-later (merge with Seerr watchlist) |

## Playback: delivery decisions

| Feature | What it does | Matinee relevance |
|---|---|---|
| Client capability/device profiles: client reports containers, codecs, max bitrate, resolution, HDR support; server builds PlaybackInfo | Decision input | **Must** (per-client profiles: browsers, mpv desktop, Chromecast generations) |
| Direct Play (file as-is, `/Videos/{id}/stream?Static=true`, range requests) | Lowest cost | **Must** ✅ (health probe also checks a sample direct stream) |
| Remux (container change only) | e.g. MKV→fMP4/TS HLS | **Must** ✅ |
| Direct Stream (video copied, audio transcoded) | Audio mismatch (DTS/TrueHD in browsers) | **Must** ✅ |
| Full transcode to HLS (TS or fMP4 segments) / progressive | Video re-encode | **Must** ✅ |
| User playback settings: max streaming bitrate (LAN / internet / Chromecast separately), allowed audio channels, prefer fMP4-HLS, enable DTS / TrueHD passthrough, enable HEVC / AV1 decoding in browser, limit max video resolution, always remux FLAC/MP3, audio VBR encoding, preferred transcode video/audio codec | Per-device overrides | **Must**: bitrate + Chromecast bitrate + resolution cap; **Should**: codec toggles; music remux **Skip** |
| Playback info overlay (stats: play method, reason for transcode, codecs, bitrate, buffer, dropped frames) | Debugging | **Must** (also shows "why transcoding") |
| Transcode reasons reported (container/video codec/audio codec/bitrate/subtitle/resolution not supported) | Diagnostics | **Must** ✅ |
| Resume settings: min resume % (default 5), max resume % (default 90 = marked played), min resume duration (seconds), audiobook thresholds | When resume points and "played" are recorded | **Must** (design: watched at 90%); audiobook **Skip** |
| Played/progress reporting (start/progress/stop, ping, session keepalive) | Watch state | **Must** ✅ |
| Throttling (pause ffmpeg when far ahead of client), throttle delay seconds | Saves GPU | **Should** |
| Segment deletion (delete old HLS segments), segment keep seconds | Saves disk | **Must** (transcode dir hygiene) |
| Transcode path, "Clean transcode directory" task | Temp storage | **Must** |
| Max muxing queue size, FFmpeg path, thread count | ffmpeg tuning | **Later** |
| Encoder preset, H.264 CRF, H.265 CRF | Quality/speed | **Should** |
| Allow HEVC encoding, allow AV1 encoding | Output codecs | **Should** (HEVC/AV1 to capable clients saves bandwidth; RDNA3 AV1 encode has a height-alignment bug) |
| Deinterlace method (yadif, bwdif), double-rate | Interlaced sources | **Later** (sports broadcasts may be interlaced; unsure) |
| Audio: stereo downmix algorithm (e.g. Dave750, NightmodeDialogue, RFC7845, AC-4; unsure of exact list), audio boost when downmixing, max audio channels | Downmix quality | **Should** (dialogue-boost downmix is valued for TV) |
| Remove DoVi / HDR10+ metadata for single-dynamic-format devices (10.11) | Avoid black screens | **Should** (Chromecast/Google TV HDR quirks) |
| Bitrate auto-detect / network test | Pick quality automatically | **Should** |
| Playback speed control (0.5–2x), press-and-hold 2x (JE) | Speed | **Should** |
| Audio track and subtitle track switching mid-stream (restarts transcode when needed) | Track choice | **Must** ✅ |
| "Remember audio/subtitle selections" across episodes; "Play default audio track" vs preferred audio language | Track defaults | **Must** (per-user language profiles in design) |
| Autoplay next episode, next-episode prompt, skip forward/back lengths (user setting) | Binge | **Must** |
| "Are you still watching" prompt (unsure whether 10.11 web has it) | Stop runaway playback | **Should** (kids fall asleep; saves debrid/torrent work) |
| Picture-in-picture, AirPlay (Safari) | Browser features | **Should** (PiP free in browser) |
| Aspect ratio modes (auto, cover, fill) | Fit | **Must**; plus desktop Auto Crop (below) |
| Queue / Now Playing with reorder, repeat, shuffle | Queue | **Should** |
| Fullscreen, volume, mute, seek bar with trickplay thumbnails and chapter markers | Player chrome | **Must** |
| Remote/LAN distinction by LAN networks setting (bitrate limit applies to remote) | Network-aware quality | **Must** (VPN remote clients look remote) |

## Playback: hardware acceleration and tone mapping

| Feature | What it does | Matinee relevance |
|---|---|---|
| HW accel choice: None, AMD AMF, Intel QSV, NVIDIA NVENC, VA-API, VideoToolbox, Rockchip RKMPP (V4L2 unsure) | Backend | **Must**: VA-API on the AMD 7900 XTX (`/dev/dri`); others **Skip** (no such hardware) |
| VA-API device path (`renderD128` vs `renderD129`) | GPU selection | **Must** (iGPU vs dGPU choice; DRI_PRIME note in memory) |
| Per-codec hardware decode toggles: H.264, HEVC, MPEG-2, VC-1, VP8, VP9, AV1, HEVC 10-bit, VP9 10-bit, HEVC RExt 4:2:2/4:4:4 8/10-bit (12-bit unsure) | Which codecs decode on GPU | **Must** (auto-detect via `vainfo`, override list) |
| Prefer OS-native DXVA/VA-API decoders | Decoder path | **Later** |
| Hardware encoding enable; Intel low-power encoders | Encode on GPU | **Must** (VA-API encode); low-power **Skip** |
| Tone mapping HDR/DoVi → SDR: OpenCL (needs ROCm on AMD) or Vulkan/libplacebo (no ROCm) | Watch HDR on SDR clients | **Must**: use the Vulkan/libplacebo path; ROCm is known to wedge this GPU (memory note) |
| Tone-mapping algorithm (none, clip, linear, gamma, reinhard, hable, mobius, bt2390), mode (auto, max, rgb, lum, itp), range (auto/TV/PC), desaturation, peak, param | Tone-map tuning | **Should** (bt2390 default; expose 2–3 knobs) |
| VPP tone mapping (Intel only), 3D LUT tone mapping on Intel/RK3588 (10.11) | Intel-specific | **Skip** (AMD hardware) |
| Dolby Vision Profile 5 / 8 handling | DoVi playback | **Must** for profile 8 (common in WEB-DL 2160p, which the profile prefers); P5 via libplacebo **Should** |
| Enable subtitle burn-in on GPU / more accurate ASS during HW transcode (10.11) | Burn-in performance | **Must** |
| Fallback fonts folder + "enable fallback fonts" | Font coverage for ASS/CJK | **Should** |
| Trickplay hardware decode / HW MJPEG encode | Fast thumbnail generation | **Should** |

## Trickplay (seek thumbnails)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Library option "Enable trickplay image extraction", "Extract trickplay images during library scan", "Save trickplay images next to media" | When thumbnails are built | **Must** (after import, in the download window) |
| Server trickplay settings: HW decoding, HW MJPEG encoding, only key frames, scan behavior (blocking/non-blocking), process priority, image interval (ms), width resolutions (e.g. 320), tile width/height, JPEG quality, qscale, thread count | Generation tuning | **Should** (sane defaults, few knobs) |
| "Generate Trickplay Images" scheduled task | Background generation | **Must** |
| Trickplay replaced when media file replaced (10.11) | Upgrade consistency | **Must** |
| Trickplay for not-downloaded streams | Not in Jellyfin | **Later**: Matinee should show downloaded-range bar instead for torrent/debrid streams (design §5) |

## Subtitles (Jellyfin side; merge with Bazarr audit)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Embedded subtitle policy per library: allow all, only text, only image, none | Which embedded tracks appear | **Should** |
| Subtitle extraction on the fly (text tracks extracted to WebVTT/ASS for the browser) | Avoid burn-in for text subs | **Must** |
| Extracted subtitles/attachments cache, pruned on file replace | Cache | **Must** |
| Burn-in policy per user: Auto, all complex formats (ASS/SSA + image), all, only image formats (PGS/VobSub/DVB) | When to burn in | **Must** (design: burn image subs only when needed) |
| Client-side ASS rendering (JavascriptSubtitlesOctopus / libass-wasm) and experimental PGS rendering in browser | Avoid transcode for styled/image subs | **Must** for ASS (anime/fansub styling); PGS rendering **Should** (avoids burn-in on 4K remux) |
| Subtitle mode per user: Default, Smart (show when audio is not preferred language), Only forced, Always, None; subtitle language preference | Auto-selection | **Must** (kids: forced/SDH preferences in design) |
| Subtitle appearance: size, weight, font, color, background, drop shadow/outline, vertical position, preview; "native subtitle styling" can be disabled (10.11) | Styling | **Must** (merge with JE custom subtitle styles) |
| Remote subtitle search/download (plugins, e.g. OpenSubtitles) from item "Edit subtitles"; library options: download languages, skip if default audio matches, skip if embedded subs present, only perfect matches, save into media folders; "Download missing subtitles" task | Subtitle fetching | **Must**, but this belongs to Matinee's Bazarr replacement (merge) |
| Delete external subtitle; upload subtitle file (unsure if web supports upload in 10.11) | Manage subs | **Should** |
| Subtitle offset adjustment in web player (and JE's line-based subtitle sync) | Fix timing | **Must** (design: offset slider + alass sync) |
| Secondary subtitles (two tracks at once, unsure for web) | Language learning | **Later** |

## Casting, remote control, SyncPlay

| Feature | What it does | Matinee relevance |
|---|---|---|
| Chromecast from Jellyfin Web: Cast button, Jellyfin custom receiver app (stable/unstable selectable in user settings), separate Chromecast max bitrate | TV playback for the family | **Must** (design §13: Default Media Receiver first, custom receiver later) |
| Cast receiver shows title/artwork, supports track switch, seek, volume, queue next episode | Receiver UX | **Must** for seek/tracks/next episode; artwork **Should** |
| Cast session progress reported back to user's watch state | Resume across devices | **Must** |
| DLNA server/Play To | Removed from core in 10.9, now a plugin | **Skip** (Chromecast only) |
| Remote control of other sessions ("Play on" picker): play/pause/stop/seek, next/prev, volume, track selection, send message, browse/navigate the remote client | Control one client from another | **Should** (phone as remote for the desktop client; parent stop-kid-stream) |
| Dashboard "Active devices/sessions": now playing, progress, play method, transcode reasons, stop, pause, send message | Admin control | **Must** (merge with JE active-streams panel; protect active streams from retention) |
| SyncPlay: create/join groups, synchronized play/pause/seek, shared group queue, sync correction methods (SpeedToSync, SkipToSync), min delay settings, extra time offset, permissions | Watch together on separate devices | **Later** (family is usually in one room) |
| Session messages / broadcast to all sessions (JE admin broadcast) | Notices | **Later** |

## Live TV and DVR

| Feature | What it does | Matinee relevance |
|---|---|---|
| Tuner devices: HDHomeRun, M3U (native framerate option 10.11), tuner count, transcode/stream loop options | Live channels | **Skip** (no Live TV in household) |
| Guide data: XMLTV, Schedules Direct, channel mapping, refresh guide task | EPG | **Skip** (no Live TV) |
| DVR: recordings path, series recordings, padding, post-processing app, recording conversion | Record shows | **Skip** (Arr/debrid replaces DVR) |
| Live TV favorites (10.11), channels in home rows | UI | **Skip** (no Live TV) |

## Downloads and offline

| Feature | What it does | Matinee relevance |
|---|---|---|
| Download original file from web (permission "Allow media downloading") | Save file | **Should** |
| Offline sync in Jellyfin mobile apps (Android/Swiftfin download for offline) | Offline on phones | **Later** (design does desktop offline sync; PWA offline later) |
| Copy stream URL (for VLC/mpv) | External players | **Should** |

## Plugins (framework)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Plugin catalog with repositories (manifest URLs), install specific version, update, enable/disable, uninstall, plugin settings pages, "Update plugins" task, ABI targeting | Extensibility | **Skip** as a plugin system (features built in; one Rust app). Note the stack pins Jellyfin to the plugin ABI, a pain Matinee removes |
| Webhook plugin (Discord, Gotify, Pushbullet, Pushover, Slack, SMTP, MQTT, generic HTTP; templated payloads; events like ItemAdded, PlaybackStart/Stop, UserCreated, AuthenticationFailure, TaskCompleted) (built-in notifications were removed from core in 10.9, unsure exact version) | Notifications | **Must** as Matinee's single notification system (Web Push + ntfy), events "new episode ready", "auth failure", "task failed" (merge with Arr Connect + Seerr notifications) |
| Common plugins (Playback Reporting, Open Subtitles, TVDB, Fanart, Trakt sync, Reports, LDAP, SSO, Kodi Sync Queue, Merge Versions) | Extras | Playback Reporting **Should** (parent activity stats); Trakt sync **Later**; others **Skip** |
| File Transformation: non-destructive regex+callback patching of served jellyfin-web files; multi-plugin; reflection registration; no settings; used by Plugin Pages, Home Sections, Intro Skipper skip-button timeout, Jellyfin Enhanced | Web UI injection layer | **Skip**: Matinee owns its UI; its existence is why requests/badges/calendar live in one app now |

## Jellyfin Enhanced plugin (installed; Seerr + Arr links configured)

Configured here: Seerr enabled, Seerr results in Jellyfin search, detail-page request links, "request more" on series, 4K requests off, auto-import Jellyfin users into Seerr, trigger Seerr scan when an item is added, Arr links to Sonarr/Radarr. Other features are available but may not be turned on.

| Feature | What it does | Matinee relevance |
|---|---|---|
| Seerr results in library search (year-specific search, hide owned) | One search box for owned + requestable | **Must** (Matinee catalog search does this natively; merge with Seerr) |
| Request movie/series/specific seasons from search, detail, discovery pages; 4K toggle (off here) | In-app requests | **Must** (merge with Seerr/family mode) |
| "Request more" / missing seasons on series pages | Request remaining seasons | **Must** |
| Auto request next season when remaining episodes below threshold (optional prior-watched) | Auto-continue | **Must** = Follow / "next season when it comes out" (merge with Sonarr monitoring) |
| Auto request next movie in a collection (on start or after watch-time threshold, release-date check) | Franchise continuation | **Should** |
| Advanced request options (server, quality profile, root folder), request quota display | Power request | **Should** (quota in design; profile choice Owner-only) |
| Two-way Seerr watchlist sync | Watchlist | **Must** as one native watchlist |
| Report playback issues to Seerr | Issue reports | **Should** (merge with Seerr Issues: "bad file" → blocklist + re-grab) |
| Fix mismatched series by TVDB ID | Rematch | **Must** (merge with Identify) |
| Import Jellyfin users into Seerr, audit request permissions | User sync | **Skip** (one user DB) |
| Trigger Seerr scan when item added | Availability sync | **Skip** (one DB, no sync) |
| Arr links (Sonarr, Radarr, Bazarr) from detail pages for admins | Jump to management | **Must** as in-app: title page has "Manage" (monitoring, files, history, releases, subtitles) for Owner |
| Sync audio-language and Arr tags into Jellyfin metadata | Tag unification | **Must** = one tag system |
| Calendar (Sonarr/Radarr/Shoko upcoming; day/week/month/agenda; filter cinema/digital/physical; watched/watchlist marks) | Upcoming view | **Must** (design §12 calendar + iCal) |
| Requests & downloads page (Seerr request states + Arr queue progress, history, issues; non-admins see own) | Status of my requests | **Must** (Matinee: my requests + download progress per title) |
| Quality badges (resolution, source, HDR, DV, HDR10+, IMAX, 3D, codec, audio format), audio-language flags (dimmed when partial), color age ratings, genre icons | At-a-glance media info | **Should** (resolution/HDR/ratings badges **Must**-lite on posters) |
| Community/critic scores, MDBList ratings (IMDb, Letterboxd, Metacritic, Trakt; key), TMDB reviews, Wikidata awards, Letterboxd link | Ratings and reviews | **Later** |
| "Elsewhere": streaming availability by region (TMDB key) | Where else it streams | **Later** |
| Release dates (cinema/digital/physical) on details | Movie availability | **Must** (merge with Radarr release dates) |
| File size, watch progress, audio languages on details | Info | **Should** |
| Cast ages and birthplaces | Trivia | **Skip** (low value) |
| Custom pause screen (title, plot, rating, progress after delay) | Pause overlay | **Later** |
| Auto-pause on tab switch / auto-resume / auto PiP | Browser player behaviour | **Later** |
| Automatic intro/outro skip using segments; `O` key to skip | Skip | **Must** (see segments) |
| Age rating / advisories / genres card at playback start | Content notice | **Should** (kids/parents) |
| Bookmarks (`B`), timeline markers, bookmarks page | Save moments | **Later** |
| Subtitle styling (font, size, color, background, position, outline/shadow, live preview); line-based subtitle sync (`Shift+S`) | Subtitles | **Must** (merge with subtitle appearance + offset slider) |
| Keyboard shortcuts with rebinding (search `/`, home, dashboard, Quick Connect, random, speed, aspect, info, frame step, seek 0–90% with digits, next audio/sub track) | Power keys | **Should** (rebinding **Later**) |
| Random button (filters by type, watched) | "Pick something" | **Should** (kids like it) |
| Catch Up (swipe review of unwatched) | Triage backlog | **Later** |
| Hidden content (hide titles from library/recs/calendar/search per user, restorable) | Per-user hide | **Should** (merge with family-mode "hidden vs blurred") |
| Spoiler Guard (blur unwatched episode art/titles/plots, also trickplay/chapters/search) | Spoiler-free | **Later** |
| Household activity feed (recent watches, favorites, reviews, active streams) | Family feed | **Should** (parent activity page in design) |
| Reviews and half-star ratings, optionally saved as Jellyfin rating | User ratings | **Later** |
| Active streams header counter + session panel (codec, bitrate, direct/transcode) | Live stream status | **Must** (merge with dashboard sessions, Hearth indicator) |
| Maintenance mode (login banner countdown, lock out non-admins, daily schedule) | Planned downtime notice | **Later** |
| Branding (logo, banners, favicon, app icon, loading screen), Jellyfish theme colors | Cosmetics | **Skip** |
| Admin defaults for new users, apply to all users; per-user settings stored server side | Settings model | **Must** (server-stored per-user prefs with household defaults) |
| Translations (30+ locales) | i18n | **Later** |
| Connection tests for integrations | Test buttons | **Must** (every external service: debrid, indexers, qBittorrent, TMDB) |

## Dashboard, activity, logs, scheduled tasks

| Feature | What it does | Matinee relevance |
|---|---|---|
| Dashboard home: server name/version, OS, item counts and storage space (10.11), paths (data, cache, logs, metadata, transcode, web), active sessions, recent devices, restart/shutdown, scan all libraries | Overview | **Must** (status page in design; disk budget per library) |
| Startup UI with migration progress and log viewer (local networks only, 10.11); HTTP 503 + Retry-After during startup | Safe startup | **Should** (clients show "server starting" instead of errors) |
| Refuses to start with <2 GB free in data dirs; path misconfiguration detection at startup (10.11) | Safety checks | **Must** (health checks: disk, mounts present, `/mnt/stuff` mounted before scanning so a missing mount never looks like deleted media) |
| Activity log: logins, failed logins, playback start/stop, user created/deleted/locked/password changed, plugin installed/updated, task failed, subtitle downloaded, item added (some unsure), filter by user vs system, "Clean activity log" retention | Audit trail | **Must** (merge with Arr history and Seerr request log into one event log) |
| Logs: list log files, view and download, log rotation, log level via `logging.json` | Debug | **Must** (log viewer in design admin pages) |
| Scheduled tasks list with progress, run now, cancel, last result, triggers (daily at time, weekly, interval, on startup) with max runtime | Job scheduler | **Must** ✅: one job engine for scans, trickplay, segment detection, subtitle search, retention, RSS, backups (merge with Arr tasks) |
| Built-in tasks: Scan media library, Refresh people, Extract chapter images, Generate trickplay images, Media segment scan, Clean transcode directory, Clean cache, Clean log directory, Clean activity log, Clean collections and playlists, Optimize database, Update plugins, Download missing subtitles (plugin), Keyframe extractor (plugin), Refresh guide (Live TV), audio normalization (music) | Specific jobs | **Must** for scan/trickplay/segments/cleanups/DB optimize; plugin update, guide, music **Skip** |
| Server general settings: server name, preferred display language, cache path, metadata path, Quick Connect toggle, login disclaimer, custom CSS, splash screen, scan concurrency, image encoding limit | Global config | **Must** subset (name, paths) |
| Server metadata defaults: preferred language/country, chapter image resolution, dummy chapter duration | Defaults | **Should** |
| SQLite locking modes, EF Core DB, in-memory metadata cache (10.11) | DB internals | **Skip** (implementation detail; but note Jellyfin's DB lock pains: use WAL + a single writer) |

## Backups

| Feature | What it does | Matinee relevance |
|---|---|---|
| Built-in backup/restore (10.11): create, list, restore snapshots of the metadata DB and config; scheduled backups; restore only on same system; `BackupApi` | Disaster recovery | **Must** ✅: scheduled SQLite snapshot (online backup API) + config, retention count, restore from UI/CLI; also export of watch state |
| External updater backups (home-services `update-containers.py --apply` archives `/srv` roots, verifies checksums, keeps rollback images) | Stack-level backups | **Should**: Matinee's backup must slot into this updater (one container, one `/srv/matinee`) |

## Networking

| Feature | What it does | Matinee relevance |
|---|---|---|
| LAN networks (CIDRs) and "known proxies" | Local vs remote classification, trust X-Forwarded-For | **Must** (VPN subnet counts as trusted/remote-quality per setting) |
| Base URL | Run under a sub-path | **Should** (tls-proxy setup) |
| Local HTTP/HTTPS ports, public ports, bind addresses, IPv4/IPv6 toggles | Listening | **Must** (port + bind) |
| Built-in HTTPS with cert path/password (deprecated 10.11, removal 10.12) | TLS | **Skip** (tls-proxy/DuckDNS cert handles it) |
| Allow remote connections + remote IP filter (allow/deny list) | Access control | **Should** (default: LAN + VPN only, per design) |
| Published server URIs (per-subnet override of advertised URL) | Correct URLs for clients | **Must** for Chromecast/receiver URLs and Web Push links (signed LAN URL) |
| Auto-discovery (UDP 7359 client discovery) | Clients find server | **Later** (desktop client first-run discovery is nice) |
| UPnP port mapping | Removed in 10.9 (unsure) | **Skip** (VPN-only remote) |
| CORS / CSP for web client (Jellyfin Desktop 2.0 had fixes) | Browser security | **Must** (tight CSP, same-origin web app) |

## Devices

| Feature | What it does | Matinee relevance |
|---|---|---|
| Devices list: device name, app + version, last user, last active; custom display name; delete (signs out) | Device management | **Must** |
| Per-device options (custom name), per-user device access restriction | Restrict users to devices | **Later** (kid TV-only rules could use it) |
| Client capabilities stored per device | Playback decisions | **Must** |

## API

| Feature | What it does | Matinee relevance |
|---|---|---|
| Full REST API with OpenAPI spec and Swagger UI (`/api-docs`), WebSocket for session commands and library-changed events | Clients and automation | **Must** for Matinee's own API (OpenAPI for Hearth/CLI); Jellyfin-compatible API **Skip** (design §17: no TV apps) |
| Auth via `Authorization: MediaBrowser Token=…` / `X-Emby-Token` / API key | API auth | **Skip** compat; Matinee tokens instead |
| `GetSystemStorage` (10.11) | Storage info | **Must** (status page) |
| Consumers today: Seerr (auth, library sync, availability), Homepage tiles, janitor (watched state, active streams), Arr "Jellyfin" connection (refresh), maintenance probes (plugins present, sample direct stream) | Integrations to replace | **Must**: each must be covered internally or by Matinee's status endpoint before Jellyfin is retired |

## Jellyfin Desktop (formerly Jellyfin Media Player) 2.0 / 2.1

| Feature | What it does | Matinee relevance |
|---|---|---|
| Qt WebEngine shell around jellyfin-web + libmpv player | Native player with web UI | **Must**: Matinee desktop = QML + libmpv (design §13) |
| Direct play of nearly everything, hardware decoding (mpv `hwdec`), more formats without transcoding | Avoid server transcodes | **Must** |
| Audio passthrough (AC3, E-AC3, DTS, DTS-HD, TrueHD) over HDMI/S/PDIF (fixed again in 2.1.0-pre2); audio device selection; channel layout (stereo/5.1/7.1) | Receiver audio | **Should** (desktop to AV receiver) |
| User `mpv.conf` support and mpv settings UI (tooltips) | Power tuning (shaders, upscaling, HDR) | **Should**: allow a user mpv.conf/profile and scripts |
| HDR passthrough via mpv (depends on Wayland/compositor; unsure for arbor) | HDR on HDR display | **Should** (design says HDR passthrough; OLED is HDR) |
| MPRIS media controls (2.0) | Desktop media keys, Hearth now-playing | **Must** (Hearth integration) |
| Screensaver/idle inhibit during playback (D-Bus required in 2.0) | No blanking mid-movie | **Must** |
| Fullscreen, Escape exits fullscreen, remembers window geometry, start fullscreen option, disable UI zoom option, force HTML5 player option | Window behaviour | **Must** (fullscreen/geometry); others **Skip** |
| Default playback speed setting; rate options match web | Speed | **Should** |
| Multi-profile support (CLI flags), `--config-dir`, `--log-level`, log rotation (10 logs) | Profiles/debug | **Should** (log rotation, log level) |
| Startup connection retries indefinitely (Escape cancels); backdrop shown before playback | Resilience | **Must** (never block UI thread; retry with visible status) |
| TV mode / 10-foot layout, remote/CEC navigation (present in JMP 1.x; unsure in 2.0) | Couch UI | **Skip** (Chromecast is the TV) |
| Refresh-rate switching to match video (JMP 1.x option; unsure in 2.0) | Judder-free playback | **Later** |
| Uses the server's jellyfin-web (always external web client since 1.11) | UI updates with server | n/a (Matinee QML is native) |
| Local patch "Auto Crop Now": Aspect Ratio action runs mpv `cropdetect` briefly (~350 ms), applies `video-crop` without transcoding, rejects crops keeping <50% of either dimension, retries 3x, dark-tuned threshold, manual only, any regular aspect choice removes crop | Remove letterbox/pillarbox on ultrawide/OLED | **Must** (Ben built it; port into Matinee's mpv player, desktop only) |
| Offline downloads | Not in Jellyfin Desktop | **Must** per Matinee design (desktop offline sync) |
| Jellyfin MPV Shim (separate app; cast-to-mpv target) | Remote-controlled mpv | **Later** (Matinee desktop as a "Play on" target) |

---

## Integration notes

- **One catalog, one item model.** Jellyfin, Sonarr/Radarr/Sportarr, Seerr and Stremio each keep their own ID for the same title, and much local glue exists only to sync them: the Arr "refresh Jellyfin" connections, Seerr's library sync and "scan on item added", JE's TVDB mismatch fixer, and the janitor's series-identity repair. In Matinee a title exists once (TMDB/TVDB/TheSportsDB IDs). Files, streams, requests, monitoring, segments, trickplay and subtitles hang off it, and Jellyfin's "missing episodes" view becomes the default state of the catalog.
- **One metadata engine.** Jellyfin providers, Sonarr/Radarr metadata, Seerr's TMDB browsing and the Sportarr plugin all fetch the same data. Use one fetcher with one artwork cache, and use it for both catalog browsing (Seerr/Stremio role) and library display (Jellyfin role). Keep the Sportarr naming `{League}/Season {Year}/... S{Year}E{N} ... ptN` so existing sports files match without renaming.
- **One user and permission model.** Jellyfin users and parental controls, Seerr users and request permissions/quotas, and JE's per-user settings merge into Matinee accounts. Owner/Adult/Kid/Guest roles map onto Jellyfin's admin, library access, deletion, transcoding, download, remote-control and SyncPlay flags. Jellyfin's max rating, block-unrated, allow/block tags and access schedule become the kid auto-allow rules plus explicit per-kid approvals. The filter must apply on every path: search, home rows, Next Up, calendar, collections, people pages, Stremio catalogs, cast receiver URLs and iCal. Import Jellyfin users, watched/resume/favorites and Seerr request history on first run.
- **One tag system.** Jellyfin tags (parental allow/block), Arr tags (the `keep` tag used by the janitor, JE's tag sync), and Seerr's blocked tags become one set. `keep` becomes Keep mode.
- **One request flow.** JE's Seerr search, request buttons, auto-next-season, auto-next-movie, watchlist sync and requests/downloads page are all native in Matinee: the same search box returns owned, streamable and requestable titles, and Follow replaces "auto request next season".
- **One job scheduler.** Jellyfin scheduled tasks (scan, trickplay, chapter images, segment detection, cleanups, DB optimize, backups), Arr tasks (RSS, refresh, housekeeping), Bazarr searches and janitor passes run in one scheduler with one tasks page and run-now/cancel. Heavy media jobs (trickplay, chromaprint, ffprobe sweeps) obey the download window, and none run while a stream is transcoding on the GPU.
- **One notification and event system.** Jellyfin's webhook-style events (item added, playback, auth failure, task failed), Arr Connect events, Seerr request/approval notifications and JE's admin broadcasts become one event bus. It feeds Web Push, ntfy (with Approve/Deny actions), the activity log, the parent activity page and the Hearth indicator.
- **One activity/history log.** Jellyfin activity log, Playback Reporting-style stats, Arr history and Seerr request log go into one queryable event table with per-user filters and retention.
- **Watched state drives retention directly.** The janitor reads Jellyfin watched state and active sessions over HTTP today. Matinee's retention reads its own play state and session table: watched-by-everyone, never delete what is streaming, and drop trickplay, segments and extracted subs together with the file.
- **One playback decision engine** for all sources (local file, debrid HTTPS, torrent partial file): direct play, remux, direct stream (audio only) or VAAPI transcode with Vulkan/libplacebo tone mapping (never ROCm OpenCL). Per-client profiles cover browsers, the mpv desktop client and Chromecast generations. "Why transcoding" is always reported. Subtitles are extracted to WebVTT or rendered client-side for ASS, and burned in only for image subs on clients that cannot render them.
- **Segments shared by players.** Intro/credits/recap/preview segments (chapter names, then chromaprint, then black-frame) are stored once and used by the web player, desktop mpv, the Chromecast sender and the future custom receiver. Per-user skip/auto-skip settings sync everywhere, and the Outro segment drives the Up next prompt and "keep next N ready".
- **Subtitles: one pipeline.** Jellyfin's embedded/external track handling, its subtitle downloader plugin options, JE's styling and line sync, and Bazarr's search/scoring/sync become one subtitle subsystem with per-user language profiles and one appearance setting used by every client.
- **Status and health in one place.** Jellyfin's dashboard (sessions, storage, item counts, paths), the startup safety checks, Homepage tiles and the updater probes (plugins present, sample direct stream) become one status page plus a machine-readable health endpoint that `update-containers.py --check` can call. A health check must verify `/mnt/stuff` is mounted before any scan or retention pass.
- **Backups.** Jellyfin 10.11's built-in backups (DB + config, scheduled, restorable) plus the Arr apps' backups become one scheduled Matinee backup of its SQLite DB and config, which fits the existing updater's `/srv` archive and rollback flow.
- **No plugin framework and no web patching.** File Transformation and JE exist because Jellyfin's UI is closed to extension. Matinee builds those features in, so there is nothing to pin to a plugin ABI and no Jellyfin-compatible API (design §17).
