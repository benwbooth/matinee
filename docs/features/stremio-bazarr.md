# Stremio

Stremio is a media centre (desktop v4 Qt/v5 shell, web app at web.stremio.com, Android/Android TV, iOS web, Chromecast casting) that has no content of its own: everything (catalogs, metadata, streams, subtitles) comes from **add-ons** speaking a small HTTP/JSON protocol. A local **streaming server** (Node, `server.js`) streams torrents, transcodes to HLS, proxies subtitles and casts. A Stremio account syncs the library, watch progress and installed add-on collection across devices. Matinee's design calls itself "like Stremio" and must be a Stremio add-on *client*; this inventory lists what the client and server do.

Sources: Stremio add-on SDK docs (github.com/Stremio/stremio-addon-sdk, docs/api), stremio-web `development` branch source (src/routes/*, Settings sections), stremio-core behaviour. Features marked "(unsure)" were not confirmed in source/docs.

## Add-on protocol: transport

| Feature | What it does | Matinee relevance |
|---|---|---|
| Manifest URL install | An add-on is identified by its `…/manifest.json` URL; the client GETs it and caches it in the user's add-on collection. | **Must** |
| Resource URL scheme | `GET {base}/{resource}/{type}/{id}.json` and `{base}/{resource}/{type}/{id}/{extra}.json` where extra is `key=value&key=value` URL-encoded (e.g. `search=foo`, `genre=Action&skip=100`). | **Must** |
| Config in URL path | Configurable add-ons put user config (often base64/JSON, debrid API keys) in the path before `/manifest.json`; client stores the full URL. | **Must** (Torrentio/Comet/MediaFusion use this; keys stored server-side, never shown to kids) |
| CORS / HTTPS | Add-ons must serve CORS; web client requires HTTPS add-ons (except localhost). | **Must** (Matinee fetches server-side, so CORS is moot; still accept http:// on LAN) |
| Cache headers | Handlers return `cacheMaxAge`, `staleRevalidate`, `staleError` → `Cache-Control`. | **Should** (honour in server-side add-on cache) |
| Response timeouts / parallel fan-out | Client queries every add-on that declares a resource+type+idPrefix in parallel and shows results as they arrive. | **Must** (stream list streams in progressively) |
| `stremio://` deep links | `stremio://…/manifest.json` installs; `stremio:///detail/{type}/{id}` opens a title. | **Should** (accept add-on install links in the Add-on page; Hearth "Add to Matinee") |

## Add-on protocol: manifest

| Feature | What it does | Matinee relevance |
|---|---|---|
| `id`, `name`, `description`, `version` | Required identity fields. | **Must** |
| `resources` (string or object form) | List of `catalog`, `meta`, `stream`, `subtitles`, `addon_catalog`; object form `{name, types, idPrefixes}` narrows per resource. | **Must** |
| `types` | `movie`, `series`, `channel`, `tv` (plus arbitrary custom types, e.g. `anime`, `other`). | **Must** movie/series; **Later** channel/tv; custom types shown as "Other" |
| `idPrefixes` | Only route ids with these prefixes (e.g. `tt`, `kitsu:`, `yt_id:`) to the add-on; ignored for catalogs. | **Must** (Matinee's ids map to IMDb `tt` + `tt…:S:E` for episodes) |
| `catalogs[]` `{type,id,name,extra}` | Declares catalog rows. | **Must** |
| `extra[]` `{name,isRequired,options,optionsLimit}` | Declares supported filters: `search`, `genre`, `skip`, `date` (EPG); `isRequired: true` catalogs (e.g. search-only) must not appear as home rows. | **Must** |
| `addonCatalogs[]` | Add-on can publish catalogs of other add-ons (community add-on lists). | **Later** |
| `config[]` `{key,type,default,title,options,required}` | Declarative config form (text/number/password/checkbox/select) rendered by the client. | **Should** |
| `behaviorHints.configurable` / `configurationRequired` | Shows Configure button (opens `{base}/configure`) / Configure instead of Install. | **Must** (owner configures Torrentio-style add-ons) |
| `behaviorHints.adult` | Adult content warning. | **Must** (hide adult add-ons from kids and Adult role unless allowed) |
| `behaviorHints.p2p` | Add-on returns P2P streams that expose IP. | **Should** (Matinee routes torrents via qBittorrent behind PIA; show badge) |
| `behaviorHints.epgProvider` | Live TV guide catalogs with `date` extra. | **Skip** (no live TV use) |
| `background`, `logo`, `contactEmail` | Display/contact metadata. | **Should** (logo in Add-ons page) |
| `stremioAddonsConfig` | Signature block used by the stremio-addons.net community list. | **Skip** (third-party listing detail; unsure of spec) |

## Add-on protocol: catalog / meta

| Feature | What it does | Matinee relevance |
|---|---|---|
| Catalog request `extra.search` | Full-text search inside an add-on catalog; Stremio Search page fans out to every catalog with `search` extra. | **Must** (merge with Matinee TMDB search; kids: catalog search only) |
| Catalog `extra.genre` | Filter by one of `options`. | **Must** (Discover genre filter) |
| Catalog `extra.skip` | Pagination in steps of 100; <100 results = end. | **Must** (infinite scroll) |
| Meta Preview object | `id,type,name,poster` (+posterShape, genres, imdbRating, releaseInfo, links, description, trailers). | **Must** |
| Full Meta object | Adds background, logo, videos, runtime, language, country, awards, website, released, director/cast, links, behaviorHints. | **Must** (but TMDB stays the primary metadata; add-on meta used for non-IMDb ids, e.g. anime `kitsu:`) |
| `posterShape` square/poster/landscape | Per-item poster aspect. | **Should** |
| `videos[]` Video object | Episodes/channel videos: id, title, released, thumbnail, season, episode, overview, available, streams (inline streams skip other add-ons), trailers. | **Must** (series episode lists for add-on-only titles) |
| Meta `links[]` | Cast/director/genre links that open search or another catalog; reserved `imdb`, `share`, `similar`. | **Should** |
| `behaviorHints.defaultVideoId` | Opens a "movie-like" item straight to its stream list. | **Should** |
| `behaviorHints.isLive`, `hasScheduledVideos`, EPG `startTime/endTime` | Live channel/EPG support. | **Skip** (no live TV) |
| Trailers | Meta `trailers` (YouTube) / trailer streams; Stremio plays them in-app. | **Should** (TMDB trailers too) |

## Add-on protocol: stream

| Feature | What it does | Matinee relevance |
|---|---|---|
| `url` stream | Direct HTTP(S)/RTMP stream (debrid links from Torrentio+Premiumize etc.). | **Must** (proxied through Matinee for range/subs/transcode) |
| `infoHash` + `fileIdx` + `sources` | Torrent stream; largest file if no fileIdx; extra trackers/DHT in `sources`. | **Must** (hand to qBittorrent stream path or debrid cache check) |
| `ytId` | YouTube video. | **Later** (trailers) |
| `externalUrl` | Open in browser/other app (Netflix link). | **Should** (show "Open on Netflix" button, from Watchhub-style add-ons) |
| `nzbUrl` + `servers` | Usenet NZB streaming (newer server). | **Skip** (Usenet low priority) |
| `rarUrls`/`zipUrls`/`7zipUrls`/`tgzUrls`/`tarUrls`, `fileMustInclude` | Stream a file from inside archives. | **Skip** (archives rejected by safety rules) |
| `name` / `title`→`description` | Stream label (quality, size, seeders, cached flag emoji). | **Must** (parse with release parser; Matinee re-scores instead of trusting text) |
| `subtitles[]` on stream | Stream-specific subtitles. | **Must** |
| `behaviorHints.bingeGroup` | Next episode auto-selects a stream from the same group (same add-on + quality). | **Must** (merge with Matinee's "same release group/quality for next ep" logic) |
| `behaviorHints.notWebReady` | Forces playback via streaming server (transcode/proxy). | **Must** (feeds Matinee direct/remux/transcode decision) |
| `behaviorHints.proxyHeaders` | Request/response headers to add when proxying `url`. | **Must** (some debrid/HTTP sources need UA/Referer) |
| `behaviorHints.countryWhitelist` | Geo availability. | **Skip** (single household, one country) |
| `behaviorHints.videoHash`, `videoSize`, `filename` | OpenSubtitles hash/size/name passed to subtitle add-ons. | **Must** (merge with Bazarr hash matching; feeds on-demand subs while streaming) |
| Stream list grouping & add-on filter | Meta details page lists streams per add-on with an add-on filter dropdown. | **Must** for Owner/Adult "Choose stream" sheet; hidden for kids (auto-pick) |
| Auto-select / "play best" | Stremio v5 can autoplay the first/last-used stream (binge). | **Must** (Matinee picks best via profile scoring) |

## Add-on protocol: subtitles

| Feature | What it does | Matinee relevance |
|---|---|---|
| Subtitles resource | `GET /subtitles/{type}/{id}/videoHash=…&videoSize=…&filename=….json` → `[{id,url,lang,label}]`. | **Must** (Matinee subtitle provider type "Stremio add-on", merge with Bazarr providers) |
| `lang` ISO 639-2 + `label` | Language and picker label for multiple variants. | **Must** |
| OpenSubtitles v3 official add-on | Default subtitles add-on (hash + IMDb id). | **Must** equivalent (Matinee's OpenSubtitles.com provider covers it) |

## Built-in / official add-ons

| Feature | What it does | Matinee relevance |
|---|---|---|
| Cinemeta | Official metadata + Popular/New/Featured catalogs keyed on IMDb ids; series episode lists; search. | **Must** equivalent via TMDB (Matinee native), Cinemeta optional |
| OpenSubtitles v3 | Subtitles. | **Must** (native provider) |
| Local Files add-on | Indexes video/torrent files on the local disk and lists them as streams / a "Local" catalog. | **Must** (Matinee library = local files first in play order) |
| WatchHub | "Where to watch" external links. | **Later** (TMDB watch providers) |
| YouTube add-on | YouTube channels as `channel` type. | **Skip** (not part of media stack) |
| Community add-ons (Torrentio, Comet, MediaFusion, AIOStreams, Trakt lists, TMDB add-on…) | Third-party stream/catalog sources. | **Must** compatibility (test against Torrentio, Comet, AIOStreams manifests) |

## Add-ons page (catalog & install)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Installed / Official / Community tabs | Lists installed add-ons and browsable add-on catalogs. | **Must** installed; **Later** community browsing |
| Filter by type, search add-ons | Narrow list. | **Should** |
| Add by URL ("Add add-on", paste URL) | Install from manifest URL. | **Must** |
| Add-on details modal | Shows description, types, catalogs, version, URL. | **Should** |
| Configure / Uninstall | Opens `/configure`; removes from collection (protected official add-ons can't be removed). | **Must** |
| Share add-on (copy URL) | Copy manifest link. | **Should** (owner only; URL may hold API keys, warn) |
| Add-on ordering | Order of the collection determines stream/catalog order; v4 had no UI, users reorder via the account API/third-party "addon manager". | **Must** (Matinee: drag to reorder, per-add-on enable for streams/catalogs/subtitles separately) |
| Collection synced to account | Same add-ons on every device. | **Must** (server-side, household-wide; per-user enable for kids) |
| Per-kid add-on visibility | Not in Stremio. | **Must** (design: kids see only parent-enabled catalogs) |

## Board (home) and Discover

| Feature | What it does | Matinee relevance |
|---|---|---|
| Continue Watching row | Library items with progress, newest first; dismiss (remove from CW) per item. | **Must** ✅ (per user; merge with Jellyfin resume) |
| Catalog rows from add-ons | Every non-required catalog becomes a row. | **Must** |
| Board catalog picker ("Spotlight"/board settings, v5) | Choose and reorder which catalogs appear on the board. | **Should** (per-user home layout; parent sets kids') |
| Discover page | Browse one catalog at a time with type / catalog / genre dropdowns, infinite scroll, side preview pane. | **Must** |
| Search page | Fan-out search across all searchable catalogs, rows per catalog; v5 adds search history/suggestions (unsure on details). | **Must** |
| Notifications (new episodes) | Board shows a notification for new episodes of library series (per item "Receive notifications" toggle); dismissible. | **Must** (merge with Matinee Web Push "new episode"/"ready to watch"; per-user per-series toggle) |
| Blur unwatched episode thumbnails | Spoiler protection setting. | **Should** |

## Library

| Feature | What it does | Matinee relevance |
|---|---|---|
| Add to / remove from library | Bookmark a title (movies/series/channels). | **Must** (= favourites/watchlist; merge with Seerr watchlist, Jellyfin favourites) |
| Library type filter | All / movie / series / other. | **Must** ✅ |
| Sort | Last watched, A–Z, Z–A, most watched, watched, not watched (exact list may vary by version). | **Must** ✅ |
| Watched / unwatched marks | Per movie, per episode, per season (mark season watched), "mark as watched up to here". | **Must** ✅ |
| Progress / resume point | Stored per library item (`state.timeOffset`, `duration`, `video_id`); resumes from last episode. | **Must** ✅ |
| Watched bitfield per series | Compact record of which episodes were watched, synced. | **Must** (Matinee stores per-episode rows) |
| Library sync across devices | Datastore synced to Stremio account. | **Must** (Matinee server is the source of truth) |
| Import Stremio library | Not a Stremio feature; Matinee needs `stremio-importer` port. | **Must** ✅ (design §14) |

## Calendar

| Feature | What it does | Matinee relevance |
|---|---|---|
| Calendar page | Month grid of upcoming/aired episodes of library series, day list, click to open episode. | **Must** (merge with Sonarr/Radarr/Sportarr calendar) |
| Subscribe calendar (iCal) | Integrations > "Subscribe to calendar" gives an iCal URL (webcal) of library episodes; guest users can't. | **Must** (merge with Arr iCal feed; per-user token URL) |

## Meta details page

| Feature | What it does | Matinee relevance |
|---|---|---|
| Hero (background, logo, description, rating, runtime, year, genres, cast links) | Title page. | **Must** |
| Season picker + episode list with thumbnails, air dates, watched ticks | Series navigation. | **Must** |
| Stream list (per add-on, filter) | See add-on stream section. | **Must** |
| Trailer button | Plays trailer. | **Should** |
| Share | Copy web link to title. | **Should** |
| Add to library / Notifications toggle | See Library. | **Must** |
| Ratings (like/dislike, recent versions) | Thumbs up/down shown on details (unsure if synced/public). | **Later** |
| "Play" resumes last episode/stream | One-click resume. | **Must** |

## Player (web/desktop/Android)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Subtitles menu | Choose track from embedded + add-on subtitles; grouped by language with variants; Off. | **Must** |
| Subtitle delay/offset stepper | ± offset in steps; persisted per item (subtitleDelay). | **Must** (merge with Bazarr manual offset; option to save offset back to the file) |
| Subtitle size, vertical position | In-player and in settings. | **Must** |
| Subtitle text/background/outline colour, bold, ASS styling on/off | Settings > Player. | **Should** |
| Default subtitle language, default audio language | Settings > Player. | **Must** (per user; merge with Bazarr language profile and Jellyfin user prefs) |
| Audio track menu | Pick embedded audio track. | **Must** |
| Playback speed menu + hold-to-speed-up (v5) | 0.25–2×; long-press for temporary speed. | **Should** |
| Next-episode popup + autoplay | Popup N s before end (duration setting, 0 = off); autoplay next video toggle. | **Must** |
| Binge watching | Next episode uses a stream with the same `bingeGroup`. | **Must** |
| Episodes side drawer | Browse/jump episodes without leaving the player. | **Should** |
| Statistics (torrent) | Peers, speed, completed %, info hash copy. | **Should** (merge with qBittorrent torrent detail; "downloaded ranges" seek bar per design) |
| Options menu: copy stream link, copy magnet, download video, download subtitles, play in external player (VLC/mpv/Infuse etc.) | Utility actions. | **Should** copy link / open in mpv for Owner; **Skip** for kids |
| Seek keys | Arrow seek duration, Shift+arrow longer seek (settings). | **Must** (desktop/web shortcuts) |
| Keyboard shortcuts page | Settings > Shortcuts lists all keys. | **Must** (house rule: searchable shortcuts) |
| Volume slider + change indicator, mute | Basic. | **Must** |
| Media Session API | OS/phone lock-screen controls, media keys. | **Must** (web + MPRIS on desktop) |
| Buffering indicator, error screen with retry | Playback feedback. | **Must** (plus "try next stream" fallback) |
| Picture-in-picture | Browser PiP (unsure if exposed in Stremio UI). | **Later** |
| Watched at threshold | Item marked watched near end (Stremio uses ~90%? unsure of exact value). | **Must** (design: 90%) |
| Discord Rich Presence (desktop) | Shows what's playing in Discord. | **Skip** (not wanted) |

## Casting

| Feature | What it does | Matinee relevance |
|---|---|---|
| Chromecast from web/Android (Cast SDK) | Cast button in player; Chromecast loads the stream from the streaming server (must be reachable on LAN). | **Must** (design §13) |
| Cast devices menu (desktop via server) | Streaming server discovers Chromecast / DLNA devices on LAN and casts. | **Must** Chromecast; **Skip** DLNA (no DLNA devices) |
| Subtitles on cast | Subtitles converted to WebVTT and sent with the cast. | **Must** |
| Sender as remote | Play/pause/seek, track switch from phone/desktop. | **Must** |
| Progress written back while casting | Resume point saved. | **Must** |
| AirPlay | iOS web casting (via Safari native AirPlay; unsure of official support). | **Skip** (no Apple TV in household) |

## Streaming server

| Feature | What it does | Matinee relevance |
|---|---|---|
| Torrent streaming engine | Streams `infoHash` sequentially with piece prioritisation around the playhead, serves HTTP ranges. | **Must** (design: via qBittorrent sequential + pieceStates; note true per-piece seek priority is missing) |
| Torrent profiles | Default / Soft / Fast / Ultra fast / custom: max connections, peer search, download/upload speed. | **Should** (map to qBittorrent per-torrent limits) |
| Caching drive + cache size | Where torrent pieces are cached and size cap (incl. "no caching"). | **Must** (= Cache mode + janitor disk budget) |
| HLS transcoding (`/hlsv2`) | Remux/transcode for non-web-ready streams; transcode profile with hardware acceleration (VAAPI/NVENC/QSV detected). | **Must** (merge with Jellyfin transcoding ladder) |
| Subtitle proxy/convert | Fetches SRT/ASS, converts to VTT, applies encoding fixes. | **Must** |
| OpenSubtitles hash endpoint | Computes hash/size of a stream for subtitle lookup. | **Must** (on-demand subs while streaming) |
| Probe (`/hlsv2/probe`) | ffprobe of remote stream for codecs/tracks. | **Must** |
| Archive / NZB streaming | Stream from RAR/ZIP; NZB via NNTP. | **Skip** (archives rejected; Usenet low priority) |
| Remote URL / HTTPS endpoint | Server can expose an HTTPS (`*.stremio.rocks`-style) URL so web/phones on LAN can use it; "Remote URL" copy. | **Must** equivalent (DuckDNS + LE cert per design) |
| Server URL selection | Client can point at a remote streaming server. | **Must** (clients point at the Matinee server) |
| Server offline warning | UI warns when server unreachable. | **Must** (status page/VPN health) |
| Casting service | See Casting. | **Must** |

## Settings (stremio-web sections: Account, Interface, Player, Streaming, Device, Integrations, Shortcuts, Help)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Account: login (email, Facebook, Apple/Google varies), sign up, guest mode, log out | Stremio account. | **Must** local accounts (design §2); **Skip** social login |
| Account: change password | | **Must** |
| Account: data export | Download account data. | **Should** (per-user export of history/library) |
| Account: delete account | | **Should** (owner deletes users) |
| Interface: UI language | Localisation. | **Later** |
| Interface: UI zoom / scale | | **Should** (desktop client) |
| Interface: blur unwatched episodes | Spoiler protection. | **Should** |
| Interface: gamepad support | Controller navigation. | **Skip** (no TV apps) |
| Interface: board catalogs | See Board. | **Should** |
| Player: subtitles language/size/colours/outline/background/ASS styling | | **Must**/**Should** as above |
| Player: default audio track language | | **Must** |
| Player: auto-play next, next-video popup duration | | **Must** |
| Player: seek / shift-seek durations | | **Should** |
| Player: play in external player | Hand URL to VLC/mpv/etc. | **Should** (owner/desktop) |
| Device (desktop): hardware decoding, video mode default/legacy, GPU video processing, audio passthrough, surround sound, mpv config editor, pause when minimised, quit on close, Esc exits fullscreen, Discord | libmpv-shell options. | **Should** hwdec/passthrough/pause-minimised in cxx-qt client; **Later** mpv.conf editor; **Skip** Discord |
| Streaming: server URL, cache drive, cache size, torrent profile, transcode profile, HTTPS endpoint | See Streaming server. | **Must** (server-side admin page) |
| Integrations: Trakt | See Trakt. | **Should** |
| Integrations: Calendar subscribe | iCal URL. | **Must** |
| Settings search | Search across settings (newer web). | **Should** (house rule: searchable help) |
| Help/About: version, links, check for updates | | **Should** |

## Accounts, profiles, sync

| Feature | What it does | Matinee relevance |
|---|---|---|
| Single account per user, no sub-profiles | Stremio has **no** multi-profile/kids support (each person needs own account). | **Must** exceed: Matinee profiles + PIN + family mode |
| Cross-device sync (library, progress, add-ons, settings) | Via Stremio API datastore. | **Must** |
| Guest mode (no account, local only) | | **Skip** (Matinee Guest = time-limited link instead) |

## Trakt integration

| Feature | What it does | Matinee relevance |
|---|---|---|
| Trakt OAuth connect/disconnect | Settings > Integrations. | **Should** |
| Scrobbling | Sends start/pause/stop to Trakt while watching. | **Should** (per user, optional) |
| Watch history import/sync | Imports Trakt watched history into library (one-way, periodic; unsure on two-way). | **Should** (merge with Sonarr/Radarr Trakt import lists into one Trakt connector) |
| Trakt catalogs | Via third-party Trakt add-ons (watchlist, lists, recommendations). | **Should** (native Trakt list → catalog row + import list) |

## Platforms

| Feature | What it does | Matinee relevance |
|---|---|---|
| Desktop app (Windows/macOS/Linux; v4 Qt+mpv, v5 shell) | Native player, bundles streaming server. | **Must** (cxx-qt + libmpv client) |
| Web app | Browser client; needs a streaming server for torrents/transcode. | **Must** (Leptos) |
| Android phone/tablet | Native app, casting. | **Must** via PWA (mobile layout) + Cast SDK in Chrome |
| Android TV / Fire TV / Samsung/LG TV apps | Living-room apps. | **Skip** (Chromecast only) |
| iOS | Web app / limited. | **Skip** (no iOS in household; PWA works anyway) |
| Offline downloads | Stremio has no official offline download (unsure for latest Android). | **Must** in Matinee desktop (design §13); exceeds Stremio |

---

# Bazarr

Bazarr is a companion to Sonarr and Radarr that syncs their series/movies, works out which subtitles are missing per a **language profile**, searches many **providers**, scores results, downloads/upgrades subtitles next to the media file, and offers subtitle tools (sync with ffsubsync, translate, mods, timing). It has history, blacklist, wanted lists, scheduler, notifications (Apprise), backups and a REST API. Matinee replaces it with `matinee-subs` (design §9); the household has not installed Bazarr yet, so nothing to migrate.

Sources: Bazarr `master` frontend source (frontend/src/pages/Settings/*, components/forms, modals, useTools.ts), backend modules (bazarr/api/*, subtitles/tools/*, custom_libs/subliminal_patch/score.py), wiki.bazarr.media.

## Library views (Series, Movies, Episodes, Movie details)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Series list | Name, audio languages, languages profile, missing-subtitle count, monitored/ended badges. | **Must** (subtitle columns on Matinee library table) |
| Movies list | Same for movies. | **Must** |
| Episodes page | Per episode: existing subs (embedded/external/badges forced/HI), missing languages, actions; expand/collapse seasons. | **Must** |
| Mass edit | Bulk-change language profile on many series/movies (Bulk action bar). | **Must** (merge with Matinee mass editor for profiles/tags/mode) |
| Edit item | Set languages profile, view audio languages. | **Must** |
| Scan disk | Re-index subtitles on disk for an item. | **Must** (part of library scanner) |
| Search (automatic) | Search missing subs for an item/episode. | **Must** |
| Manual search modal | List provider results with score, release info, matches, HI/forced flags, uploader; pick one. | **Must** (Owner/Adult only) |
| Upload subtitle | Upload a subtitle file for an episode/movie (series batch upload with episode matching). | **Should** |
| Delete subtitle | Remove external subtitle (also blacklists when deleted? — manual deletes can add to blacklist; unsure of default). | **Must** |
| Extract embedded | Extract embedded text track to external file (SubtitleToolsMenu "Extract"). | **Must** (design: extract to WebVTT) |
| Per-item history modal | History for that item. | **Should** |
| Item overview (audio languages, path, tags, profile) | Header info. | **Should** |
| Poster/table view, page size, theme (Settings > UI) | Display options. | **Skip** (Matinee UI has own layout) |

## Wanted

| Feature | What it does | Matinee relevance |
|---|---|---|
| Wanted Series / Movies | List of items missing profile languages. | **Must** (merge with Arr "Wanted/Missing" page as a "Subtitles missing" filter) |
| Search all / search selected | Bulk search wanted. | **Must** |

## History

| Feature | What it does | Matinee relevance |
|---|---|---|
| Series / Movies history | Actions: downloaded, manually downloaded, upgraded, uploaded, deleted, synced, translated, mods applied, with provider, score, language, date. | **Must** (merge into one Matinee activity/history log with acquisition and playback events) |
| Blacklist from history | Blacklist a downloaded subtitle and search again. | **Must** |
| History statistics | Chart of downloads by time range, action, provider, language. | **Later** |

## Blacklist

| Feature | What it does | Matinee relevance |
|---|---|---|
| Series / Movies blacklist | Subtitle ids (provider + id) never to download again; remove one / clear all. | **Must** (merge with release blocklist UI, separate type) |

## Languages (Settings > Languages)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Languages filter | Which languages are available to profiles. | **Must** |
| Single language mode | Save subtitles without language code in filename (`movie.srt`). | **Later** |
| Embedded tracks language: deep analyse media file | Use ffprobe/mediainfo deeply to detect audio track language. | **Must** (ffprobe in scanner) |
| Treat unknown audio language as X | Fallback for untagged audio. | **Should** |
| Treat unknown embedded subtitle language as X | Fallback for untagged subs. | **Should** |
| Language mappings | Map provider/odd language codes to Bazarr languages (newer). | **Later** |
| Languages profile: name, list of languages | Ordered languages wanted. | **Must** (per user and per title; design: per-user profiles; kids = English + forced/SDH) |
| Per-language subtitle type | Normal or HI / HI required / Non-HI only (exclude HI); Forced (foreign parts only). | **Must** |
| Per-language "Search only when…" audio condition | Always / only when audio is not this language (audio exclusion), e.g. don't fetch English subs for English audio. | **Must** |
| Cutoff | Stop upgrading once this language is obtained (any or specific). | **Should** |
| Must contain / Must not contain (release info) | Require/forbid words in subtitle release info. | **Should** |
| Use original format | Keep ASS/other format instead of converting to SRT. | **Should** (Matinee keeps original + derives WebVTT) |
| Profile tags | Tag-based automatic profile selection for series and movies (Sonarr/Radarr tags → profile); option to remove profile tags afterwards. | **Must** (merge with Matinee single tag system) |
| Default profiles for newly added series / movies | | **Must** |

## Providers (Settings > Providers)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Enabled providers list with per-provider settings | Add/remove/configure providers; test connection where available. | **Must** |
| OpenSubtitles.com (user/pass, use hash, include AI-translated, include machine-translated) | Biggest general provider. | **Must** (design) |
| Gestdown (Addic7ed proxy) / Addic7ed (user/pass, cookies, UA, VIP) | TV subs, good release-group matching. | **Must** (design lists Addic7ed) |
| SubDL (API key, AI translate, include AI) | General provider. | **Must** (design) |
| Podnapisi | Was a long-standing Bazarr provider; **not present** in current master provider list (removed or renamed — unsure). | **Should** (design lists it; verify API still works) |
| subsource.net (API key), Subsarr / SubsDump (self-hosted Subscene archives) | Subscene successors. | **Should** |
| Embedded Subtitles provider (allowed codecs, extraction timeout, HI fallback, unknown-as-fallback, fallback language) | Treats embedded tracks as a "provider" that extracts them. | **Must** (merge with embedded handling) |
| Whisper (whisper-asr endpoint, timeouts, log level, pass filename) | Generates subtitles by speech recognition; "Whisper as fallback" in Subtitle Processing. | **Later** (Ben has whisper.cpp on Vulkan; useful fallback) |
| Anime providers: Anime Tosho (search threshold), AnimeSub.info, AnimeKalesi, Jimaku (API key, name fallback, archives, AI subs), AniDB metadata (client/version) | Anime subs and mapping. | **Later** (only if household watches anime) |
| Private-tracker providers: AvistaZ, CinemaZ, HDBits, Karagarga (cookies/passkeys) | Tracker-sourced subs. | **Skip** (no accounts there) |
| Regional providers: BetaSeries, BSplayer, GreekSubs, GreekSubtitles, Hosszupuska, Ktuvit, Legendas.net, LegendasDivx, Napiprojekt, Napisy24, Nekur, Pipocas, Prijevodi Online, RegieLive, Sous-Titres.eu, SubClub, subf2m, Subs.sab.bz, Subs4Free, Subs4Series, SubsCenter, Subs.ro, Subsunacs, Subsynchro, Subtis, Subtitrari-noi, subtitri.id.lv, Subtitulamos.tv, SubX, SubtitleCat, Supersubtitles, Titlovi, Titrari, Titulky, Turkcealtyazi, TVSubtitles, Wizdom, XSubs, Yavka, YIFY Subtitles, Zimuku, Assrt, Bayflix, TsukiHime, Vladoon | Language-specific sites. | **Skip** (English household; provider trait makes adding easy) — except **Later** YIFY/TVSubtitles as extra English sources |
| Stremio subtitle add-ons as providers | Not in Bazarr. | **Must** (design: add-on subtitles; merge) |
| Provider throttling / status page | Providers that error are throttled for a period (System > Providers shows throttled providers, reason, retry time; reset). | **Must** (merge with indexer health/backoff engine) |
| Anti-captcha (Anti-Captcha, Death by Captcha, CaptchaAI) | Solves captchas for some providers. | **Skip** (prohibited bypass; also not needed) |
| Disable HTTPS certificate validation (all providers) | Advanced. | **Skip** (unsafe) |
| Metadata providers (TMDB/AniDB for ids) | Lookups for providers needing ids. | **Must** (Matinee metadata already has ids) |
| Translation provider: Google Translate, Gemini (model, batch size, keys), Lingarr (endpoint, key); score for translated subs; add translation info header | Machine translation of a subtitle into a missing language. | **Later** (household is English; low value) |

## Subtitles (Settings > Subtitles: Files, Search)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Subtitle folder: alongside media / relative path / absolute path, custom folder | Where external subs are written. | **Must** alongside; **Skip** others |
| HI extension `.hi` / `.sdh` / `.cc` | Filename tag for hearing-impaired subs. | **Must** (also `.forced`) |
| Encode subtitles to UTF-8 | Re-encode on save. | **Must** |
| chmod after download | Set file permissions. | **Should** (merge with import file-permission settings) |
| Treat embedded subtitles as downloaded | Embedded track satisfies the profile. | **Must** |
| Ignore embedded PGS / VobSub / ASS | Don't count image/ASS tracks (browsers can't render them). | **Must** (per-client: mpv can, Chromecast/browser can't → burn-in or OCR) |
| Show only desired languages | Hide other subtitle languages in UI. | **Should** |
| .strm support | Subtitles for .strm placeholder files. | **Skip** (no .strm) |
| Upgrade previously downloaded subtitles (+ days window 3 d–4 w) | Re-search for better-scored subs for recent downloads. | **Must** (merge with release upgrade engine concepts) |
| Upgrade manually downloaded or translated subtitles | Include manual picks in upgrades. | **Should** |
| Minimum score for episodes / movies (%) | Reject below threshold. | **Must** |
| Scoring weights (fixed in code) | Episode: hash 359, series 160, year 90, season 30, episode 30, source 25, release_group 20, audio_codec/resolution/video_codec/HI/streaming_service 1. Movie: hash 179, title 60, year 40, source 30, edition 30, release_group 15, others 1. Hash alone equals the max. | **Must** (port these weights as defaults; show score breakdown) |
| Adaptive searching | After initial attempts, search less often for long-missing subs. | **Must** (avoid hammering providers) |
| Search enabled providers simultaneously | Parallel provider queries. | **Must** |
| Skip video file hash calculation | Speed option. | **Should** (needed for streamed/remote files where hashing is costly; compute hash from first/last 64 KB over range requests instead) |

## Subtitle Processing (Settings > Subtitle Processing)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Sub-Zero mods on download: remove HI tags, remove style tags, remove emoji, OCR fixes, common fixes, fix uppercase, add colour, reverse RTL | Automatic clean-ups applied to every download. | **Should** HI-tag removal, common fixes, OCR fixes, uppercase; **Skip** colour/RTL |
| Automatic audio synchronization | Run ffsubsync after download when score below series/movie threshold; exclude providers from sync. | **Must** (design: alass-core; same thresholds) |
| Sync reference: audio track / embedded subtitles; prefer original-language audio | What to align against. | **Must** |
| No fix framerate; max offset seconds (60–600); golden-section search; quality checks (min quality score, max offset, max framerate deviation) | ffsubsync tuning. | **Should** (expose minimal: max offset, framerate fix, reference) |
| Generate debug file instead of syncing | Troubleshooting. | **Skip** (dev only) |
| Custom post-processing command (+ score thresholds, variables) | Run a shell command after download. | **Later** (merge with Arr "Custom Script" connection → one Matinee hook system) |
| Whisper as fallback (automatic / single-series searches) | Generate via ASR when nothing found. | **Later** |
| External webhook after subtitle download (URL, user/pass) | Call a webhook. | **Should** (merge into notification/webhook system) |

## Subtitle tools (per subtitle, also mass "Tools" on items)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Sync… | Manual ffsubsync against chosen reference (embedded audio/subtitle track or external sub) with options. | **Must** |
| Adjust times… | Shift by h/m/s/ms forward/back. | **Must** (merge with player offset "save to file") |
| Two-point fit… | Linear retime from two known lines (fixes drift). | **Should** |
| Change frame rate… | Convert between fps (23.976↔25). | **Should** |
| Translate… | Machine translate into another language. | **Later** |
| Mods: Remove HI tags, Remove style tags, Remove emoji, OCR fixes, Common fixes, Fix uppercase, Add colour, Reverse RTL | Manual application. | **Should** (HI/common/OCR/uppercase); **Skip** colour/RTL |
| Preview… | View subtitle contents. | **Should** |
| Delete / Extract | See library views. | **Must** |
| Mass tools on many items | Apply sync/mods to all subs of a series. | **Should** |

## Sonarr / Radarr (Settings > Sonarr, Radarr)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Connection (host, port, base URL, API key, SSL, timeout) | Talk to Arr. | **Skip** (Matinee is the library; no sync needed) |
| Live sync via SignalR / incoming webhooks | Immediate reaction to imports. | **Must** equivalent internally: subtitle search triggered by Matinee import event |
| Excluded tags, excluded series types (anime/daily), exclude season 0 | Don't manage these. | **Should** (as tag/profile rule in unified tag system) |
| Download only monitored / sync only monitored series/episodes/movies | Scope. | **Should** (Matinee: subtitle scope by mode — Follow/Keep/Cache, plus on-demand for Stream) |
| Defer searching until scheduled task | Batch rather than immediate. | **Should** |
| Path mappings | Translate Arr paths to Bazarr paths. | **Skip** (single process) |

## Plex / Jellyfin integration (Settings > Integrations)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Refresh Plex/Jellyfin metadata after subtitle download; mark recently added | Tell media server about new subs. | **Skip** (Matinee is the media server; just re-scan item and push to clients) |
| Plex webhook: search subtitles when playback starts | On-demand subtitle search on play. | **Must** equivalent (design: on-demand during streaming) |
| Autopulse configuration | Third-party scan trigger. | **Skip** |

## Scheduler (Settings > Scheduler, System > Tasks)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Sync with Sonarr/Radarr interval (manual, 15 min–24 h, weekly) | | **Skip** (no Arr) |
| Disk indexing: update all episode/movie subtitles from disk (day/time), use cached embedded parser results | Full rescan. | **Must** (merge with library scanner schedule) |
| Search for missing series/movie subtitles (6/12/24 h, weekly, manual) | | **Must** |
| Upgrade previously downloaded subtitles interval | | **Must** |
| Backup database + config (folder, retention, day/time) | | **Must** ✅ (merge: one Matinee backup covering everything) |
| Cleanup/other housekeeping tasks (cache, announcements, releases check) | Internal tasks listed in System > Tasks with last/next run, "run now". | **Must** (one Matinee task page for all subsystems) |
| Concurrent jobs / Jobs manager | Limit parallel background jobs; job queue view. | **Must** (unified job queue) |

## Notifications (Settings > Notifications)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Apprise-based notification providers (dozens: Discord, Telegram, ntfy, Pushover, email, Gotify, …) | Notify on subtitle download/upgrade/manual. | **Should** (merge into Matinee's single notifier: Web Push + ntfy + optional webhook) |
| Silent for manual actions | Don't notify on user-initiated actions. | **Should** |
| Notify when there are no missing subtitles (newer) | Summary notification. | **Later** |

## General / security / maintenance (Settings > General, Maintenance, UI)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Host address/port/base URL, instance name | | **Skip** (Matinee server config) |
| Authentication: none / basic / form, username/password | | **Must** ✅ (Matinee accounts; merged) |
| API key (copy/regenerate), CORS | REST API access. | **Must** ✅ (one Matinee API with tokens; merge with Arr API keys) |
| Incoming webhooks | Accept Sonarr/Radarr/Plex webhooks. | **Skip** (internal events) |
| Proxy (HTTP/SOCKS, ignored addresses) | Outbound proxy for providers. | **Must** (merge with indexer VPN proxy routing setting) |
| Updates: automatic, branch (master/development) | Self-update. | **Skip** (Nix/Docker managed) |
| Logging: debug, include/exclude filter (regex, ignore case) | Log level and filters. | **Must** (merge with one Matinee log viewer) |
| Analytics | Anonymous usage stats. | **Skip** (privacy) |
| UI: page size, theme, live badge | | **Skip** (own UI) |

## System pages

| Feature | What it does | Matinee relevance |
|---|---|---|
| Tasks | Scheduled jobs, run now. | **Must** ✅ (unified) |
| Logs | View/download/clear logs, per-entry detail modal. | **Must** ✅ (unified) |
| Providers | Provider throttle status, reset. | **Must** |
| Backups | List, create, restore, delete, download backups. | **Must** ✅ (unified) |
| Status / Health | Versions, paths, DB engine, uptime, health issues (e.g. Arr unreachable). | **Must** (merge with Matinee status/VPN health page) |
| Releases / Announcements | Changelog and project announcements. | **Skip** |
| API documentation (Swagger) | Built-in API docs. | **Should** (OpenAPI for Matinee API) |

## Integration notes

1. **One subtitle pipeline for local and streamed media.** Bazarr only handles files on disk; Stremio only handles streams (add-on subtitles, server-side hash). Matinee must run the same provider search/scoring for a file on disk, a debrid URL, and a torrent stream, using the hash (computed from range requests or `behaviorHints.videoHash`), size and filename known at play time. Stremio subtitle add-ons become one provider type alongside OpenSubtitles/Addic7ed/SubDL, all scored with Bazarr's weights, with provider throttling shared with the indexer health/backoff code.
2. **One language preference model.** Stremio's per-user "default subtitle/audio language" and Bazarr's language profiles (HI/forced/audio-exclusion/cutoff) and Jellyfin user prefs collapse into: a per-user playback preference (what to *show*) and a per-title/library subtitle profile (what to *fetch and keep*), where the fetch set is the union of the profiles of users who watch it. Kids' profile defaults to English + forced.
3. **One offset/sync tool.** Player offset slider (Stremio `subtitleDelay`), Bazarr "Adjust times"/"Sync" and automatic ffsubsync/alass after download are the same feature: offer "save this offset to the file" from the player, and auto-sync below a score threshold.
4. **One stream selection engine.** Stremio add-on streams (Torrentio/Comet text labels, `bingeGroup`) must be parsed by the same release parser/custom-format scoring as Sonarr/Radarr releases and Prowlarr results, with debrid cache status from the native debrid client; `bingeGroup` becomes "prefer same group/quality as last episode" in that engine.
5. **One library, history and watch state.** Stremio library/continue watching/watched bitfield, Jellyfin resume/favourites, Seerr watchlist, Trakt scrobbles → Matinee per-user watch state. Bazarr's subtitle history and blacklist join one activity log and one blocklist store (typed: release vs subtitle).
6. **One calendar + iCal, one notification system.** Stremio new-episode notifications and calendar, Arr calendars/iCal, Seerr request notifications and Bazarr Apprise notifications → Matinee calendar with per-user token iCal and one notifier (Web Push, ntfy, webhook), with per-event-type and per-series toggles and "silent for manual actions".
7. **One tag system.** Bazarr's tag→language-profile rules, Arr tags, janitor `keep` tag → Matinee tags driving profiles, modes and retention.
8. **One scheduler/jobs/backups/logs/status/API.** Bazarr's tasks, backups, logs, provider status and Swagger API merge with the Arr/Prowlarr equivalents into single pages and one OpenAPI-documented API.
9. **Add-on management is owner-only and household-wide**, ordered, with per-resource enable and per-kid catalog visibility (Stremio has none of this); add-on URLs carry secrets and must never be exposed to non-owner clients.
10. **Embedded and image subtitles depend on the client.** Bazarr's "ignore PGS/VobSub/ASS" is a global switch; Matinee should decide per client (mpv plays everything; browser/Chromecast need WebVTT → OCR, convert or burn-in), which ties subtitles to the transcoding decision.
