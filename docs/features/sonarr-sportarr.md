# Sonarr v4

Sonarr is the *arr PVR for TV series. It follows series from TheTVDB (through Sonarr's "Skyhook" metadata proxy). It decides which episodes are wanted (monitoring), finds releases through RSS sync and searches against Newznab/Torznab indexers, scores them with quality profiles and custom formats, sends them to a download client, and imports finished downloads into a renamed library (hardlink, copy or move). It then keeps upgrading until the cutoff is met. Everything sits behind a REST API (v3) and a React web UI.

Sources: wiki.servarr.com/sonarr (settings, library, activity, wanted, calendar, system, supported, faq pages, read from the Servarr/Wiki repo). Notes: the wiki says "Needs work to reflect v4 changes", and it now also lists some v5-only options. Those are marked **v5** below. Items marked *(unverified)* come from memory of the v4 UI and could not be confirmed in the docs.

Household context for relevance: debrid (Premiumize) is the main source and Usenet is low priority. The current `Any` profile ranks resolution first, then cached-on-debrid, then source. A `keep` tag drives retention. Jellyfin refreshes on import. Prowlarr syncs Jackett feeds into Sonarr.

## Library > Series index

| Feature | What it does | Matinee relevance |
|---|---|---|
| Series index views: Posters / Overview / Table | Three layouts with configurable poster size, columns and details | **Must**: merge with the Jellyfin library grid (one title grid) |
| Sort and filter (built-in + custom filters) | Filter by monitored, status (continuing/ended), network, genre, quality profile, tags, size, episode counts, year, root folder, etc. Custom filters can be saved | **Should**: one filter engine across movies/series/sports |
| Progress bar per series | Episodes on disk vs monitored | **Must** ✅: shows Follow/Keep state at a glance |
| Jump bar / alphabet | Quick jump by first letter | **Later** |
| Select mode / mass editor (v4 folds Mass Editor and Season Pass into the index) | Bulk change monitored, quality profile, series type, season folder, root folder (with move), tags; bulk delete (with files) | **Should**: bulk mode change (Stream/Follow/Keep) and bulk tag |
| Season Pass (monitoring overview) | Per-series grid of seasons with missing counts; toggle season monitoring in bulk | **Should**: fold into the series page plus bulk edit |
| Update All / Refresh & Scan | Refresh metadata for every series and rescan disk | **Must**: background task with a manual button |
| RSS Sync button | Run RSS sync now | **Should**: admin button |
| Search all missing (from Wanted) | Bulk automatic search | **Must** |

## Library > Add New

| Feature | What it does | Matinee relevance |
|---|---|---|
| Search by name, `tvdb:ID`, `imdb:` *(term forms partly unverified)* | Finds series via Skyhook/TVDB | **Must**: Matinee uses its catalog (TMDB plus TVDB fallback). Adding means picking a mode, not a separate search |
| Root Folder | Library folder for the series | **Must**: default per library, hidden from kids |
| Monitor: All Episodes | Monitor everything except specials | **Must**: maps to Follow + "whole back catalog" |
| Monitor: Future Episodes | Only episodes not yet aired | **Must**: the default meaning of Follow |
| Monitor: Missing Episodes | Episodes without files or not yet aired | **Must** |
| Monitor: Existing Episodes | Episodes with files, or not yet aired | **Should** |
| Monitor: Recent Episodes | Aired in the last 90 days, plus future | **Should** |
| Monitor: Pilot Episode | First episode of the first season only | **Should**: a good "try it" option for kid requests |
| Monitor: First Season | All of season 1 only | **Must**: matches Seerr per-season requests |
| Monitor: Last (Latest) Season | All episodes of the latest season | **Must** |
| Monitor Specials / Unmonitor Specials | Toggle season 0 without touching others | **Should** |
| Monitor: None | Add without monitoring | **Must**: equals Stream mode (title in the library, nothing kept) |
| Monitor New Items (All / None) *(v4; unverified wording)* | Whether newly announced seasons get monitored | **Must**: Follow should take new seasons; "Keep next N" handles the rest |
| Quality Profile | Profile to use | **Must**: per-user default quality plus a per-title override |
| Series Type: Standard / Daily / Anime | Changes search and parsing (SxxEyy vs air date vs absolute number) | **Must** (Standard, Daily); **Should** (Anime) |
| Season Folder toggle | Use season subfolders | **Should**: global naming setting; per-series toggle **Later** |
| Tags | Link series to release/delay profiles, indexers, notifications, auto tagging | **Must**: one tag system |
| Start search for missing episodes | Search right after adding | **Must**: "Follow now" vs "wait for the download window" |
| Start search for cutoff unmet episodes | Upgrade search on add | **Should** |

## Library > Series details

| Feature | What it does | Matinee relevance |
|---|---|---|
| Season list with per-season monitor toggle | Expand seasons and toggle monitoring | **Must**: per-season Follow/Keep (kids request "next season") |
| Episode table: monitored, number, title, air date, status, file quality/size, languages, custom-format score | Per-episode state | **Must** ✅ (simplified for non-admins) |
| Per-episode automatic search | Search the best release for one episode | **Must** |
| Per-episode / per-season interactive search | Show all releases with quality, CF score, size, peers, age, indexer, rejection reasons; grab any one (override) | **Must**: design §6 "interactive search page"; add a "cached on debrid" column |
| Season search (prefers season packs) | Searches whole seasons when all episodes have aired | **Must**: season packs are common and often cached on debrid |
| Episode details modal: Summary / History / Search | Overview, media info, per-episode history | **Should** |
| Episode file management: delete file, edit quality/language/release group of a file *(v4 "Manage Episodes"; unverified name)* | Correct mis-parsed files | **Should** |
| Preview Rename | Shows old→new names before renaming existing files | **Should** |
| Manual Import from the series page | Import files from any path for this series | **Should** |
| Series History tab | Grabs/imports/failures for this series | **Should**: one history across apps |
| Edit series: monitored, monitor new items, quality profile, series type, season folder, path (move files), tags | Change after add | **Must** |
| Delete series (optionally delete files, add import-list exclusion) | Remove a series | **Must**: plus a "retention will delete N GB" preview |
| Alternate titles / scene names display | Shows the aliases used in searches (from Sonarr services/XEM) | **Should**: needed for search accuracy |
| Links: TVDB, TMDB, IMDb, TVMaze, Trakt | External links | **Later** |
| Series status (continuing/ended/upcoming), network, runtime, certification, genres, ratings | Metadata display | **Must** ✅: merge with Jellyfin and Seerr metadata (one catalog) |

## Episode numbering and series types

| Feature | What it does | Matinee relevance |
|---|---|---|
| TVDB numbering as canonical | Episodes keyed by TVDB season/episode | **Must**: design uses TMDB first and TVDB as fallback. Store both mappings, or numbering mismatches break imports |
| Scene numbering via TheXEM | Maps scene release numbering to TVDB (e.g. American Dad off-by-one seasons) | **Must**: without it the parser mismatches some popular shows; also matters for streaming episode picks |
| Scene mapping / alias service (Sonarr "services" scene names) | Extra search titles per series and season | **Should**: improves searches; must ship as data |
| Absolute episode numbering (anime) | Parses `Show - 123` | **Should**: anime is likely for kids (Pokémon etc.) |
| Anime Standard Format Search (indexer option) | Also search anime with SxxEyy | **Should** |
| Daily series (air-date parsing `2021.03.04`) | Talk shows and news | **Should** |
| Multi-episode files (`S01E01E02`) | One file covers several episodes | **Must**: parser and import |
| Specials (season 0) | Separate handling, unmonitored by default | **Must** ✅ |
| Anime has no season-pack searching | Each episode searched individually | **Should**: match the behaviour but allow batch torrents for anime (debrid has them cached) |

## Wanted

| Feature | What it does | Matinee relevance |
|---|---|---|
| Wanted > Missing | Monitored, aired episodes with no file; Search Selected/All, Monitor/Unmonitor Selected, filter monitored/unmonitored | **Must** ✅: one "Wanted" across TV/movies/sports |
| Wanted > Cutoff Unmet | Files below the profile cutoff; search for upgrades | **Must** ✅: upgrades are part of Follow |
| Manual Import (from Wanted): Move Automatically vs Interactive Import | Import files from any folder; review matches and override series/season/episode/quality/language/release group; choose Move or Copy/Hardlink | **Must**: Jellyfin and Sonarr library adoption on first run, plus fixes |
| Interactive Import limit (100 files, no recursion over that) | Safety limit | **Skip**: implementation detail |

## Calendar

| Feature | What it does | Matinee relevance |
|---|---|---|
| Calendar views: Month / Week / Forecast / Day / Agenda | Upcoming and recent episodes coloured by status (downloaded, missing, unaired, on air, unmonitored) | **Must**: design §"Calendar" plus the Hearth widget; one calendar for TV, movies and sports |
| Calendar options: show episode info, unmonitored, icons, full colour, episode number style *(partly unverified)* | Display tweaks | **Later** |
| iCal feed (past 7 days, next 28 days) | `.ics` URL with options: include unmonitored, premieres only, show as all-day, filter by tags | **Should**: per-user token URL; kids' feeds show only allowed titles |
| UI > Calendar: First Day of Week, Week Column Header | Display prefs | **Should**: per-user prefs |

## Activity

| Feature | What it does | Matinee relevance |
|---|---|---|
| Queue | Items in the download client's category: progress, ETA, quality, CF, size, indexer, client, status (pending/delay, downloading, importing, warning) | **Must**: merge with the rdtclient and qBittorrent pages (one queue across debrid and torrent) |
| Queue: Show Unknown | Show client items not matched to a series | **Should** |
| Queue: Remove (remove from client, blocklist, blocklist + search, change category *(v4)*, ignore) | Queue cleanup actions | **Must** |
| Queue: Manual Import on warning items | Resolve "unable to import" items | **Must** |
| Queue: Pending items (delay profile, client unavailable) with Grab now | Push delayed releases now | **Should** |
| Queue status tooltips (e.g. "Unable to import: not an upgrade", "Episode title TBA") | Explain why an import is blocked | **Must** ✅: show reasons in plain words |
| History | Every grab, import, upgrade, failure, delete, rename, ignore, with details (indexer, URL, age, release group, client) | **Must**: one history across apps |
| History filters by event type | Filter grabbed/imported/failed/deleted/renamed | **Should** |
| Mark as Failed (from history) | Blocklist a grabbed release and search again | **Must** |
| Blocklist | Releases that will never be auto-grabbed again (failed, user blocklisted); remove entries; details | **Must** ✅: janitor stalled-release blocklisting merges here |

## Settings > Media Management: Episode Naming

| Feature | What it does | Matinee relevance |
|---|---|---|
| Rename Episodes toggle | Rename on import; when off, keep the release title (single) or original filename (season pack) | **Must** ✅ |
| Replace Illegal Characters | Replace or strip `: \ / > < ? * \| "` | **Must** ✅ |
| Colon Replacement: Delete / Dash / Space Dash / Space Dash Space / Smart / Custom | Colon handling | **Should** |
| Standard Episode Format (tokens) | Template for standard series | **Must** ✅: keep the current Jellyfin-compatible layout |
| Daily Episode Format | Template for daily series (`{Air-Date}`) | **Should** |
| Anime Episode Format (`{absolute:000}`) | Template for anime | **Should** |
| Series Folder Format | Folder template (`{Series TitleYear} [imdb-{ImdbId}]`) | **Must** ✅ |
| Season Folder Format (`Season {season:00}`) | Season folder template | **Must** ✅ |
| Specials Folder Format | Name for season 0 folder | **Should** |
| Multi-Episode Style: Extend / Duplicate / Repeat / Scene / Range / Prefixed Range | Multi-episode filename style | **Should** |
| Token dialog: space handling (space/period/underscore/dash), case (default/upper/lower) | Token modifiers | **Later** |
| Series tokens: Title, CleanTitle, TitleThe, TitleYear, CleanTitleYear, TitleTheYear, WithoutYear variants, TitleFirstCharacter, Series Year | Series name forms | **Must** (a useful subset) |
| ID tokens: ImdbId, TvdbId, TmdbId, TvMazeId | IDs in names | **Must**: IDs in folder names make re-matching reliable |
| Season/episode tokens: `{season:0}`, `{season:00}`, `{episode:0}`, `{episode:00}`, `{absolute:0/00/000}` | Numbering | **Must** ✅ |
| Air-date tokens: `{Air-Date}`, `{Air Date}` | Dates | **Should** |
| Episode title tokens: Title, CleanTitle | Titles | **Must** ✅ |
| Quality tokens: Quality Full / Title / Proper / Real | Quality in name | **Must** ✅ |
| MediaInfo tokens: Simple, Full, Audio(Codec), AudioChannels, AudioLanguages(All) with `:EN+DE` filters, SubtitleLanguages(All), Video(Codec), VideoBitDepth, VideoDynamicRange, VideoDynamicRangeType | Media info in name | **Should** |
| Other tokens: Release Group, Release Hash, Custom Formats (with name filter), Custom Format:Name | Group and CF in name | **Should** |
| Original Title / Original Filename tokens | Keep the release name | **Later** |
| Community naming presets (TRaSH) | Recommended formats | **Should**: ship one good default and skip the picker |

## Settings > Media Management: Folders, Importing, File Management, Permissions

| Feature | What it does | Matinee relevance |
|---|---|---|
| Create Empty Media Folders | Create series folders during disk scan | **Skip**: not needed with a catalog model |
| Delete Empty Folders | Remove empty series/season folders on scan and delete | **Must**: retention deletes leave folders behind |
| Episode Title Required: Always / Only for Bulk Season Releases / Never | Wait up to 48 h for a real title instead of "TBA" | **Must** ✅: the janitor's "TBA title refresh" merges here; rename later instead of blocking playback |
| Skip Free Space Check | Ignore free-space detection | **Later** |
| Minimum Free Space | Refuse import below N MB free | **Must**: merge with the janitor's emergency floor and the disk budget |
| Use Hardlinks instead of Copy | Hardlink from seeding torrents | **Must** ✅: all paths are under one `/data` mount |
| Import Using Script (+ path) | External import script | **Skip**: not needed in one app |
| Import Extra Files (+ extension list such as `srt,nfo`) | Copy subtitles/nfo next to the video; keeps `forced`/`cc` tags | **Must**: merge with the Bazarr subtitle store |
| Unmonitor Deleted Episodes | Deleted files become unmonitored | **Must**: interacts with retention (retention deletes must not re-trigger grabs) |
| Propers and Repacks: Prefer and Upgrade / Do Not Upgrade Automatically / Do Not Prefer | Revision handling | **Should** |
| Analyse video files (MediaInfo) | Read codecs/resolution/runtime | **Must**: ffprobe in the library scanner (design §4) |
| Rescan Series Folder after Refresh: Always / After Manual Refresh / Never | Disk rescan policy | **Should**: inotify makes this mostly moot |
| Change File Date: None / Local Air Date / UTC Air Date | Set mtime to the air date | **Later** |
| Recycling Bin (path) | Deleted files go here instead of being removed | **Should**: merge with the janitor (deletes go through one place) |
| Recycling Bin Cleanup (days) | Purge after N days | **Should** |
| Set Permissions: chmod Folder, chown Group | Fix permissions on import | **Later**: single-user container |

## Settings > Media Management: Root Folders

| Feature | What it does | Matinee relevance |
|---|---|---|
| Root folders list with free space | Library roots | **Must**: `/mnt/stuff/Media/{TV,Movies,Sports}`, merged with Jellyfin libraries |
| Unmapped folders | Folders in a root with no series attached | **Must**: needed for the first-run import of the existing library |
| Library Import (bulk add existing organised series from a root) | Match folders to series and choose monitor/profile for each | **Must**: one-shot migration plus later adoption |

## Settings > Profiles: Quality Profiles

| Feature | What it does | Matinee relevance |
|---|---|---|
| Name | Unique name | **Must** ✅ |
| Upgrades Allowed | Allow upgrades after the first grab | **Must** ✅ |
| Upgrade Until (quality cutoff) | Stop upgrading at this quality | **Must** ✅ |
| Qualities list: ordered, checked = allowed, groups = equal rank, Edit Groups | Ranking | **Must** ✅: the `Any` profile folds everything into one group and ranks by CF |
| Minimum Custom Format Score | Reject below this total score | **Must** ✅ |
| Upgrade Until Custom Format Score | Stop score-based upgrades at this score | **Must** ✅ |
| Minimum Custom Format Score Increment *(v4.0.x; unverified name)* | Upgrade only if the score rises by at least N | **Should**: prevents sidegrades (the current "Already downloaded" trick) |
| Custom format score table per profile | Score each CF | **Must** ✅ |
| Language (profile language) *(Sonarr v4 replaced Language Profiles with CFs; a profile-level language field exists in Radarr; unverified for Sonarr)* | Preferred audio language | **Should**: per-user language preference (design §9) |
| Size limits per quality inside the profile (**v5**) | Min/preferred/max MiB/min | **Skip**: v5 only; Matinee may use it anyway |

## Settings > Custom Formats

| Feature | What it does | Matinee relevance |
|---|---|---|
| Custom format: name, Include when Renaming | Named rule set | **Must** ✅ |
| Condition: Release Title (regex, also matched against the filename after import) | Regex on title | **Must** ✅ |
| Condition: Language (incl. Original, Except Language) | Parsed audio languages | **Must** |
| Condition: Source (WEB, BluRay, HDTV, etc.) | Source match | **Must** ✅ |
| Condition: Resolution | 480/576/720/1080/2160 | **Must** ✅: the `Any` profile ranks on this |
| Condition: Size (GB min/max) | Size window | **Must** ✅: per-minute size is better (design §6) |
| Condition: Release Group | Group match | **Must** ✅ |
| Condition: Indexer Flag (Freeleech, Internal, etc.) | Indexer flags | **Must** ✅: today "Internal" is the cached-on-Premiumize hack. In Matinee "Cached on debrid" is a native condition |
| Condition: Release Type (Single Episode / Multi-Episode / Season Pack) | Pack detection | **Must** ✅ |
| Modifiers: Negate, Required | Same-type conditions OR, different types AND; Required forces one | **Must** ✅ |
| Import/Export CF as JSON | Share TRaSH formats | **Should**: lets TRaSH CFs be imported |
| TRaSH Guides collection (external) | Standard CFs (BR-DISK, DV WEB-DL, LQ groups, etc.) | **Should**: seed defaults |

## Settings > Profiles: Delay Profiles

| Feature | What it does | Matinee relevance |
|---|---|---|
| Preferred Protocol (Usenet/Torrent) | Prefer one protocol | **Skip**: Usenet low priority. Replace with "prefer debrid cached" |
| Usenet Delay / Torrent Delay (minutes, from publish time) | Wait for better releases | **Should**: a short delay lets propers and better groups appear. Must bypass when a cached debrid copy exists |
| Bypass if Highest Quality | Skip delay for the top quality | **Should** |
| Bypass if Above Custom Format Score (+ minimum) | Skip delay for high-scoring releases | **Should** |
| Tags (default profile has none) | Scope per series | **Should**: one tag system |
| Pending queue (clock icon) | Delayed releases waiting | **Should** |

## Settings > Profiles: Release Profiles

| Feature | What it does | Matinee relevance |
|---|---|---|
| Must Contain / Must Not Contain (terms or `/regex/i`) | Hard filters | **Must** ✅: the current executable/archive title rejection rules live here; merge with the design §6 safety rules |
| Enable Profile, Indexer scope, Tags | Scope | **Should** |
| Reject Unaired Releases + Air Date Grace Period (**v5**) | Drop fakes posted before air | **Should**: fake early releases are common on public trackers |
| Allow Season Pack Before All Episodes Have Aired (**v5**) | Allow early packs | **Later** |
| (Preferred words removed; use CFs) | n/a | n/a |

## Settings > Quality (Definitions)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Quality list: Unknown, SDTV, WEBDL/WEBRip-480p, DVD, Bluray-480p/576p, HDTV-720p/1080p/2160p, Raw-HD, WEBDL/WEBRip-720p/1080p/2160p, Bluray-720p/1080p/2160p, Bluray-1080p/2160p Remux | Built-in qualities (source × resolution) | **Must** ✅: parser output |
| Title (rename the quality label) | Display name | **Later** |
| Min / Preferred / Max size (MB per minute) sliders | Size limits per quality | **Must** ✅: the 10 MB/min 4K minimum ports over |

## Settings > Indexers

| Feature | What it does | Matinee relevance |
|---|---|---|
| Newznab (with presets) | Usenet indexers | **Later**: Usenet low priority |
| Torznab (Jackett/Prowlarr presets) | Torrent indexers | **Must**: merge with the Prowlarr/Jackett engine (indexers are native in Matinee) |
| Built-in torrent indexers: BroadcasTheNet, FileList, HDBits, IPTorrents, Nyaa, TorrentLeech, Torrent RSS Feed | Native definitions | **Should** (Nyaa, RSS); others **Skip**: covered by Cardigann |
| Usenet built-ins: Fanzub, omgwtfnzbs | Native Usenet | **Skip**: Usenet low priority |
| Enable RSS / Automatic Search / Interactive Search (per indexer) | Which uses are allowed | **Must** |
| URL, API Path, API Key | Connection | **Must** (for external Torznab) |
| Categories / Anime Categories | Newznab categories to search | **Must** |
| Anime Standard Format Search | Also SxxEyy for anime | **Should** |
| Additional Parameters | Extra query params | **Later** |
| Minimum Seeders | Reject low-seed torrents | **Must**: matters less when cached on debrid; still filter uncached ones |
| Seed Ratio / Seed Time / Season-Pack Seed Time (per indexer) | Seed goals passed to client | **Should**: merge with qBittorrent seeding and the janitor ratio rule |
| Indexer Priority (1–50) | Tie-break | **Must** |
| Download Client (per indexer) | Force a client | **Should**: provider order Premiumize → AllDebrid → qBittorrent is global |
| Fail Downloads (dangerous `.lnk .ps1 .vbs .zipx`, executable `.bat .cmd .exe .sh`) | Mark as failed if bad files appear | **Must**: merge with design §6 safety rules (re-check the real file list) |
| Tags | Scope indexer to tagged series | **Should** |
| Global: Minimum Age (Usenet) | Propagation wait | **Skip**: Usenet low priority |
| Global: Retention (Usenet) | Max age | **Skip**: Usenet low priority |
| Global: Maximum Size | Reject releases above N MB | **Should** |
| Global: RSS Sync Interval (10–120 min, 0 = off) | RSS polling | **Must** |
| RSS paging back after downtime | Catch up missed releases | **Should** |
| Indexer failure backoff (up to 24 h) | Stop hammering broken indexers | **Must**: merge with Prowlarr health |
| Test button per indexer | Validate config | **Must** |

## Settings > Download Clients

| Feature | What it does | Matinee relevance |
|---|---|---|
| qBittorrent | Torrent client | **Must**: kept backend, driven via WebUI API |
| Other torrent clients (Aria2, Deluge, Download Station, Flood, Hadouken, rTorrent, Transmission, uTorrent, Vuze, Freebox) | Alternatives | **Skip**: qBittorrent only |
| Usenet clients (SABnzbd, NZBGet, NZBVortex, Pneumatic, Download Station) | Usenet | **Later**: Usenet low priority |
| Torrent / Usenet Blackhole | Drop files into a watch folder | **Skip**: native clients cover it |
| (rdtclient as fake qBittorrent today) | Debrid bridge | **Must**: replaced by native debrid clients (Premiumize first) |
| Host, Port, Use SSL, URL Base, Username, Password, API key | Connection | **Must** (qBittorrent) |
| Category / Post-Import Category | Label downloads; recategorise after import | **Must** (category); **Should** (post-import category: marks "done" for seeding) |
| Recent Priority / Older Priority | Client queue priority by air recency | **Should**: maps to "urgent vs window" in the planner |
| Initial State (Start / Force Start / Pause) | qBittorrent state on add | **Should** |
| Sequential order / First and last first *(qBittorrent options in Sonarr; unverified for v4)* | Download order | **Must**: required for torrent streaming (design §5) |
| Client Priority (1–50, round robin at equal priority) | Choose between clients | **Must**: provider order |
| Remove Completed (per client) | Remove from client once imported and seed goals are met | **Must**: merge with janitor seeding rules |
| Remove Failed (per client) | Remove failed downloads from client | **Must** ✅ |
| Global: Enable Completed Download Handling | Auto-import finished downloads | **Must** ✅ |
| Global: Redownload Failed | Search again after a failure | **Must** ✅ |
| Global: Redownload Failed from Interactive Search | Also retry when the failed grab was manual | **Should** |
| Failed download detection (password-protected, repair failures; Usenet only by default) | Detect failures | **Should**: for torrents/debrid the janitor's stalled rules define failure |
| Remote Path Mappings (host, remote path, local path) | Translate client paths | **Should**: needed only while qBittorrent sits in another container; same `/data` mount today |
| Seed goals compatibility (qBittorrent supports ratio and time via API) | Set per-torrent limits on add | **Should** |

## Settings > Import Lists

| Feature | What it does | Matinee relevance |
|---|---|---|
| Trakt List / Trakt Popular / Trakt User (watchlist, watched, collection) | Auto-add from Trakt | **Later**: requests replace lists for this household |
| Plex Watchlist / Plex Watchlist RSS | Auto-add from Plex watchlist | **Skip**: no Plex in household |
| IMDb Lists | Auto-add from IMDb list | **Later** |
| AniList / MyAnimeList | Anime lists | **Later** |
| Simkl | Simkl user lists | **Later** |
| Sonarr (another instance) | Sync from another Sonarr | **Skip**: single instance |
| Custom List (JSON URL) | Generic list | **Later** |
| Per-list options: Enable Automatic Add, Monitor (same options as Add New), Root Folder, Quality Profile, Series Type, Season Folder, Tags, search on add *(partly unverified)* | How listed series are added | **Later** |
| List Update Interval (advanced) | Poll interval | **Later** |
| Clean Library Level: Disabled / Log Only / Keep and Unmonitor / Keep and Tag | Act on series no longer on any list | **Skip**: retention is the janitor's job |
| Import List Exclusions | Never re-add these series | **Should**: same concept as "Deny" in requests. Merge with Seerr blocklist |
| Stremio add-on catalogs as "lists" | Not in Sonarr | **Should**: Matinee-native equivalent of import lists (Follow everything in a catalog row) |

## Settings > Connect (Notifications)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Triggers: On Grab, On Import, On Upgrade, On Import Complete, On Rename, On Series Add, On Series Delete, On Episode File Delete, On Episode File Delete For Upgrade, On Health Issue (+ Include Health Warnings), On Health Restored, On Application Update, On Manual Interaction Required | Event types | **Must**: one event bus. Users subscribe per event ("new episode of X ready") |
| Emby / Jellyfin (library update) | Refresh media server after changes | **Skip**: Matinee *is* the library |
| Plex Media Server, Kodi | Library update / popup | **Skip**: not used |
| ntfy | Push via ntfy | **Must**: screentime-style action buttons; merge with Seerr notifications |
| Webhook | JSON POST | **Should**: Hearth and Home Assistant style integrations |
| Discord, Telegram, Slack, Email, Gotify, Pushover, Pushbullet, Apprise, Signal, Join, Prowl, Pushcut, SendGrid, Mailgun, Simplepush, Notifiarr, Twitter | Other notifiers | **Later**: Web Push and ntfy cover the household. Apprise alone would cover most |
| Custom Script (env vars per event) | Run a script | **Later** |
| Trakt (scrobble collection) | Sync collection to Trakt | **Later** |
| Synology Indexer | Tell Synology indexer | **Skip**: no Synology |
| Tags on connections | Only notify for tagged series | **Should**: per-user subscriptions replace this |
| Notification failure backoff + health warning | Back off broken notifiers | **Should** |

## Settings > Metadata

| Feature | What it does | Matinee relevance |
|---|---|---|
| Kodi (XBMC) / Emby metadata: tvshow.nfo, episode .nfo, series images, season images, episode thumbs (+ URL in NFO) | Write sidecar metadata | **Later**: Matinee keeps metadata in its DB; NFO export only for portability |
| Plex metadata (`.plexmatch`) | Plex matching hints | **Skip**: no Plex |
| Roksbox, WDTV | Legacy players | **Skip**: devices not used |
| Kometa (deprecated) | Kometa integration | **Skip**: deprecated upstream |
| Metadata source (Skyhook → TVDB), not configurable | Where series data comes from | **Must**: TMDB with TVDB fallback (design §4) |

## Settings > Tags

| Feature | What it does | Matinee relevance |
|---|---|---|
| Tags linking series ↔ delay profiles, release profiles, indexers, notifications, download clients *(v4 added client tags)*, import lists | Scoping by tag | **Must**: one tag system across all media types; `keep` tag = Keep mode |
| Tag usage view (what uses each tag) | Shows links | **Should** |
| Auto Tagging (v4): rules by genre, network, root folder, series type, status, year, original language, quality profile, etc. *(conditions partly unverified)* | Automatic tags from metadata | **Should**: drives family auto-allow rules (genre/rating) and retention |

## Settings > General

| Feature | What it does | Matinee relevance |
|---|---|---|
| Bind Address, Port, URL Base, Instance Name | Host config | **Must** (bind/port); **Should** (URL base) |
| Allowed Hosts | Host header allowlist | **Should**: security hardening |
| Enable SSL (cert path/password, SSL port) | Native HTTPS | **Later**: tls-proxy exists |
| Authentication: Basic / Forms / External (proxy) / OIDC (**v5**) | Login mechanism | **Must** ✅: Matinee has real user accounts and passkeys (merge with Jellyfin/Seerr users) |
| Authentication Required: Enabled / Disabled for Local Addresses | LAN bypass | **Skip**: a LAN bypass is unsafe with kid accounts (see the CVE note in the wiki) |
| Trusted Networks (reverse proxy) | Trust proxy headers | **Should** |
| API Key (+ regenerate) | API auth | **Must** ✅: per-user API tokens for Hearth/desktop |
| Certificate Validation: Enabled / Disabled for Local / Disabled | TLS checks | **Should** |
| Proxy: HTTP(S)/SOCKS4/SOCKS5, host, port, auth, ignored addresses, bypass local | Outbound proxy | **Must**: indexer traffic goes through the VPN proxy (design §7) |
| Log Level: Info / Debug / Trace | Logging | **Must** ✅ |
| Analytics toggle | Send usage data | **Skip**: no telemetry |
| Updates: Branch, Automatic, Mechanism (Built-in/Script/Docker), Script path | Self-update | **Skip**: Nix/Docker managed |
| Backups: Folder, Interval (7 d), Retention (28 d) | Scheduled DB backups | **Must** ✅ |

## Settings > UI

| Feature | What it does | Matinee relevance |
|---|---|---|
| First Day of Week, Week Column Header | Calendar | **Should** (per user) |
| Short/Long Date Format, Time Format (12/24 h), Show Relative Dates | Dates | **Should** (per user) |
| Theme Light/Dark/Auto | Theme | **Must** |
| Enable Color-Impaired Mode | Accessible colours | **Should** |
| UI Language | Localisation | **Later** |

## System

| Feature | What it does | Matinee relevance |
|---|---|---|
| Status > Health checks: invalid API key, update available, proxy failures, system time off, allowed hosts, no/unavailable download client, completed download handling off, bad (Docker) remote path mapping, downloading into root folder, permissions, client removes completed, client sorting enabled, no indexers for RSS/search/interactive, indexers failing, Jackett /all endpoint, indexer client invalid, notifications failing, series removed from TVDB, lists failing, import list / series missing root folder, read-only mount, recycle bin not writable | Problems shown as warnings or errors | **Must**: one status page (design: "Status page, VPN health"). Add VPN/forwarded-port and debrid account checks |
| Status > Disk Space | Free space per mount | **Must** ✅: merge with the disk budget |
| Status > About (version, runtime, DB, paths, uptime) | Info | **Should** |
| Tasks > Scheduled: Application Check Update, Backup, Check Health, Clean Up Recycle Bin, Housekeeping, Import List Sync, Messaging Cleanup, Refresh Monitored Downloads, Refresh Series, RSS Sync (each runnable now; shows interval, last and next run) | Background jobs | **Must** ✅: one scheduler for all subsystems (download windows, retention, subtitles, indexer sync) |
| Tasks > Queue (running/queued commands with duration) | Command queue | **Should** |
| Backup: Backup Now, Restore (upload zip), download, delete | Manual backups | **Must** ✅ |
| Updates: version history and release notes | Changelog | **Later** |
| Events (info-level log in a table, clear) | Lightweight event log | **Should** |
| Log Files (rolling 1 MB, debug/trace files, updater logs, download, delete) | Log viewer | **Must**: admin page |

## API and integration surface

| Feature | What it does | Matinee relevance |
|---|---|---|
| REST API v3 (`/api/v3/*`, X-Api-Key) with OpenAPI docs | Full control (series, episodes, queue, history, commands, calendar, release, config) | **Must**: Matinee's own API for clients (one API) |
| Release push (`/api/v3/release/push`) | External tools (autobrr) push releases for evaluation | **Later** |
| Command API (RefreshSeries, EpisodeSearch, SeasonSearch, MissingEpisodeSearch, RssSync, RenameFiles, Backup, etc.) | Trigger tasks | **Must** (internal) |
| SignalR live updates | Push UI updates | **Must**: Matinee uses its own WebSocket/SSE (design §3) |
| Sonarr-compatible API shim for Prowlarr/Seerr/Homepage | Not in Sonarr; design question | **Should**: Homepage widgets and Prowlarr during migration (the design already exposes Torznab) |
| Homepage widget (queue/wanted/series counts) | Third-party | **Should**: covered by the status page |

---

# Sportarr

Sportarr (github.com/Sportarr/Sportarr, GPL-3.0) is an *arr for sports events. It began as a Sonarr fork in October 2025 and was then rewritten (ASP.NET + EF Core backend, React/TypeScript frontend, port 1867). Its unit is the **league** (UFC, NFL, F1, Premier League, WWE…) rather than a series. Leagues have seasons and events, and fight cards can be split into **parts**. Metadata comes from **sportarr.net**, Sportarr's own metadata service. The repo carries a `thesportsdb` topic tag and league fields are TheSportsDB-shaped (`strLeague`, `strSport`), so its data likely derives from TheSportsDB, but sportarr.net is the live source. It names files TV-style (`League/Season 2024/… s2024e12 … {sportarr-ev-ID}`) and ships Plex, Jellyfin, Emby and Kodi metadata agents that query sportarr.net. It also has an alpha **IPTV DVR**. It exposes Sonarr-compatible `/api/v1` and `/api/v3` shims so Prowlarr, Decypharr and Maintainerr work with it.

Sources: GitHub README and tree, wiki.sportarr.net (initial setup, following, file naming), `docs/ARCHITECTURE.md`, `docs/RELEASE_NAMING.md`, and the frontend sources (`AddLeagueModal.tsx`, `LeagueDetailPage.tsx`, `settings/*.tsx`, pages) and `EventPartDetector.cs` on `main` as of 2026-11-26. Current household setup: UFC monitored future-only, Main Card part by default, 4K preferred with 1080p fallback, no historical search, Jellyfin Sportarr plugin.

## Leagues (Library)

| Feature | What it does | Matinee relevance |
|---|---|---|
| League search and Add League | Search sportarr.net leagues (by name, sport) and add with options | **Must**: sports in the one catalog |
| Leagues page (library grid, progress bar per league) | Library of leagues | **Must** ✅: merge with the TV/movie library views |
| Event search page: browse events by sport (Baseball, Basketball, Fighting, Football, Golf, Hockey, Racing, Soccer, Tennis), by date, by name, location | Find individual events and add them alone | **Should**: "Watch this one fight" without following the promotion |
| League detail: seasons, events table (title, date, status Not Started/Live/Completed/Postponed/Cancelled, monitored, quality, file) | Per-league view | **Must** ✅ |
| Per-event monitor toggle, manual (interactive) search, auto-select best quality | Event-level control | **Must** |
| Per-event part toggles (Early Prelims / Prelims / Main Card / Post Show, or Full Event) | Choose card parts for one event | **Must**: household follows Main Card only |
| League Files modal / Scan Results | Show files on disk per league | **Should** |
| Move League to a Different Root Folder (optionally move files) | Relocate | **Later** |
| Delete league (optionally delete folder and all files) | Remove | **Must** |
| More > Sync / Deep Sync | Re-fetch all events from sportarr.net (fixes missing events after team-selection changes) | **Must**: metadata refresh with a "full resync" option |
| Stats page: coverage by league, disk usage by league, files by quality, DVR recordings | Library stats | **Should**: merge into one stats page, which helps retention decisions |

## League monitoring options (Add/Edit League)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Monitor Events: All Events | Past, present and future | **Should** |
| Monitor Events: Future Events | Only events not yet held (added-while-upcoming stays monitored after airing) | **Must**: current UFC setting. Include "today" events (date-only events are missed after midnight, a known Sportarr gap the bootstrap works around) |
| Monitor Events: Current Season Only / Latest Season Only / Next Season Only | Season scoping (Latest = last season with real data; stays during the off-season) | **Should** |
| Monitor Events: Recent Events (last 30 days) | Short backfill | **Should** |
| Monitor Events: Special Events Only (finals / playoffs / preseason) | Only special games across seasons | **Should**: e.g. "Super Bowl every year" |
| Monitor Events: None (manual only) | Add without monitoring | **Must**: equals Stream mode for sports |
| Team selection (team sports): choose teams to follow; "No teams selected = not monitored" | Only events with those teams | **Must** if any team sports are followed; **Should** otherwise |
| Finals and championships / Postseason / Preseason: Off / Selected teams / All teams | Per-phase team scoping | **Should** |
| "Monitor those special events from": Every season / Future / Current / Latest / Next / Recent | How far back specials reach | **Later** |
| Show all events (Keep every game in the library) + "Remove them" cleanup | Store non-followed games unmonitored; remove when turned off (keeps monitored, with file, downloading, recording, delayed, manually added) | **Should**: maps to Stream-mode catalog entries |
| Fighting event types (UFC: PPV, Fight Night, DWCS; fetched per league) with per-type quality profile | Choose which card types | **Must**: household sets `SPORTARR_UFC_EVENT_TYPES` |
| Monitored parts (fighting sports): Early Prelims, Prelims, Main Card, Post Show; "Full Event" (whole card as one file); apply to existing events toggle | Card part selection | **Must** ✅: Main Card default |
| Promotion-specific segments: WWE/AEW PLE (Countdown/Kickoff/Pre-Show, Main Show; AEW Zero Hour), ONE (Lead Card/Prelims, Main Card) | Other part vocabularies | **Later**: only if wrestling or ONE gets followed |
| Session types (motorsport and other session-based leagues; e.g. practice/qualifying/race; list comes from metadata) with per-session quality profile; "No sessions selected = none monitored" | Choose sessions | **Should**: F1 is a likely future add |
| Event facet picker (dimensions from a league schema) | Generic event filters for leagues with other structure | **Later** |
| Root Folder (per-root default quality profile and download category cascade) | Where files go | **Must** |
| League Quality Profile (overridable per session/event type) | Default quality | **Must** |
| Delete Events After N days (0 = forever; daily; unmonitor + delete via recycle bin) | Per-league retention | **Must**: merge with the janitor and Cache mode expiry (one retention engine) |
| Search for missing events on add/update | Backfill search | **Must**: off for UFC today |
| Search for upgrades on add/update | Cutoff search on add | **Should** |
| Custom Search Query Template (one per line, tokens `{League} {Year} {Month} {Day} {HomeTeam} {AwayTeam}`…, preview) | Override search strings for odd release naming | **Should**: sports release naming varies a lot |
| Tags (control which indexers are used) | Scope | **Should**: one tag system |
| Allow highlights releases | Accept highlight packages instead of full events | **Should**: kids may prefer highlights; default off |
| Enable IPTV DVR / Automatic DVR scheduling / DVR Channel Preference | Record from IPTV | **Skip**: alpha feature; no IPTV source |

## Following teams and athletes

| Feature | What it does | Matinee relevance |
|---|---|---|
| Library > Follow > Teams (Soccer, Basketball, Ice Hockey, Football, Baseball, Rugby, Volleyball, Handball, Cricket, Australian Football, Netball, Field Hockey, Lacrosse, Gaelic) | Follow a team across all its leagues (cups, internationals) with team-scoped leagues | **Should**: "Follow" a team equals Follow mode for sports |
| Follow > Athletes: fighters tracked per event (monitor only cards they appear on; new bookings on league refresh) | Follow a fighter | **Should**: "follow this fighter" is a natural UFC request |
| Team-sport athletes followed via current team (roster resolution, follows trades) | Follow a player | **Later** |
| Unfollow keeps already-monitored events | Safe unfollow | **Should** |
| Teams page: badge, country/sport filter, bulk League Settings (Monitor Events, Quality Profile) | Team browser | **Later** |

## Wanted / Calendar / Activity

| Feature | What it does | Matinee relevance |
|---|---|---|
| Wanted: Missing Events and Cutoff Unmet (league, sport, date, quality filters) | Wanted lists | **Must** ✅: merge with Sonarr Wanted |
| Calendar: month/agenda, All Sports filter, Monitored Only / All Events filter, TV Only, "Live Now", "TV Schedule Available", legend (Downloaded/Missed/Monitored/LIVE) | Sports calendar | **Must**: one calendar plus the Hearth widget. "Live now" is a nice extra |
| Activity > Queue (progress, client, protocol, quality, size; remove from client, blocklist, change category, ignore) | Download queue | **Must**: one queue |
| Activity > Pack import: "Import Pack" scans multi-event packs and matches files to monitored events with confidence; Choose Video; Import Anyway; Retry Import | Handle event packs (e.g. a whole UFC weekend) | **Must**: sports packs are common |
| Activity > History (grabbed/imported/failed, matched event, confidence, decision) | History | **Must**: one history |
| Activity > Blocklist (Blocklist Only / Blocklist and Search / Do not Blocklist) | Blocklist | **Must** ✅: one blocklist |
| Show Unknown Events Items | Show unmatched client items | **Should** |
| Column chooser / page size | Table options | **Later** |

## Library import

| Feature | What it does | Matinee relevance |
|---|---|---|
| Library Import page: pick a folder, recursive scan, auto-match to events (from API / in DB / will create new event), unmatched list, import mode Move or Hardlink/Copy, recent folders | Adopt existing sports files | **Must**: first-run migration of `/mnt/stuff/Media/Sports` |
| Embedded `SPORTARR` Matroska tag and `{sportarr-ev-ID}` token read on import/scan | Exact event match from file | **Must**: existing files carry the token, and the importer must read it (merge with the release parser) |

## Settings > Media Management

| Feature | What it does | Matinee relevance |
|---|---|---|
| Root Folders (with default quality profile and download client category override per root) | Library roots | **Must** |
| Rename Events toggle (off = keep source filename) | Rename on import | **Must** ✅ |
| Standard Event Format + Event Folder Format; presets incl. "Original Filename"; "Custom format" when edited; Available Tokens | Naming templates | **Must**: keep the current layout so Jellyfin-era files stay valid |
| `{Sportarr Id}` token (`sportarr-ev-2338110`) and `{Season}{Episode}` (`s2024e12`, season = year) | Reliable matching IDs | **Must** ✅: keep writing them for portability |
| Create League Folders / Create Season Folders / Create Event Folders | Folder structure (`UFC/Season 2024/`, optional `UFC 310/`) | **Must** ✅ |
| Group Events by Type or Session (e.g. `WWE/Season 2026/RAW/`, `PLE/`; unknown → `Other`) | Subfolders per event type | **Later** |
| Enable Multi-Part Episodes (pt1/pt2/pt3 suffix for card parts) | Part files share an episode number | **Must** ✅: Main Card file naming today |
| Reorganize Folders on Rename; Rename Files with path preview | Bulk rename/move existing | **Should** |
| Replace Illegal Characters | Filename safety | **Must** ✅ |
| Import Extra Files + Extra File Extensions; User-Rejected Extensions | Sidecars and blocked types | **Must**: merge with the subtitle/extras importer and safety rules |
| Use Hardlinks instead of Copy | Hardlink import | **Must** ✅ |
| Minimum Free Space / Skip Free Space Check | Disk guard | **Must**: one disk budget |
| Minimum Import Duration | Reject too-short files (samples, highlights) | **Must**: good guard for sports fakes |
| Missing File Deletion Grace Period | Wait before treating vanished files as deleted | **Should** |
| Unmonitor Deleted Events | Deleted → unmonitored | **Must** (same as Sonarr) |
| Propers and Repacks (Prefer and Upgrade / Do Not Upgrade Automatically / Do Not Prefer) | Revision handling | **Should** (same as Sonarr) |
| Change File Date (None / Local Air Date / UTC Air Date) | mtime | **Later** |
| Recycle Bin Path / Recycle Bin Cleanup | Soft delete | **Should**: one recycle bin |
| Set Permissions | chmod/chown | **Later** |
| Delete Empty Folders | Cleanup | **Must** |
| Drop Folders / Download Client Working Folders | Watch folders for manual drops; ignore client temp dirs | **Later** |

## Settings > Profiles / Quality / Custom Formats / TRaSH

| Feature | What it does | Matinee relevance |
|---|---|---|
| Quality Profiles (built-in 1080p and 4K; clone; qualities list with groups; Upgrade Until quality or group; Upgrade Until CF Score; Minimum Score Increment) | Same model as Sonarr | **Must** ✅: one profile engine, with the `Any` profile shared |
| Qualities list (Unknown, SDTV, DVD, HDTV/WEBDL/WEBRip/WEB/Bluray 480p–2160p, Remux, Raw-HD) | Same quality set as Sonarr, plus "WEB 1080p/2160p" groups | **Must** ✅ |
| Quality Definitions (min / preferred / max size per quality) | Size limits | **Must** ✅: per-minute sizes need event runtimes, so use the card length estimate |
| Custom Formats: conditions with Negate/Required; Release Type (Pack vs Single Event); Size; import CF from JSON; presets; Included in renaming | CF engine | **Must** ✅: one CF engine; add the sports release types |
| TRaSH Guides integration: Recommended vs Standard setup, sync CFs and size limits, auto-sync, auto-apply scores, profile templates, language score sets (French Multi/VOSTFR, German) | Pull TRaSH data | **Should**: TRaSH import as an optional seed for all media types |
| Delay Profiles (Preferred Protocol, Usenet/Torrent Delay, Bypass if Highest Quality, Bypass if Above CF Score, tags) | Same as Sonarr | **Should**: one delay engine |
| Release Profiles (Required / Ignored / Preferred keywords with scores, tags, indexer) | Sonarr v3-style keyword rules | **Must** (required/ignored); preferred words **Skip** (CFs cover it) |

## Settings > Indexers

| Feature | What it does | Matinee relevance |
|---|---|---|
| Torznab, Newznab, Generic Torrent RSS, Nyaa, BroadcasTheNet, FileList, IPTorrents, TorrentLeech | Indexer types | **Must** (Torznab/native); Newznab **Later** |
| Prowlarr / Jackett sync (Sonarr v1/v3 API shim) | Indexers pushed by Prowlarr | **Skip**: Matinee is the indexer manager |
| Enable RSS / Automatic / Interactive Search, Categories, Priority, Download Client, Tags | Per-indexer use | **Must** (same as Sonarr) |
| Minimum Seeders, Seed Ratio, Seed Time, Season-Pack Seed Time | Torrent settings | **Should** |
| Grab Limit / Query Limit (per hour), Request Delay (ms), Indexer HTTP Timeout | Rate limits | **Must**: merge with Prowlarr rate limits |
| Early Release Limit, Multi Languages, Allow zero-size releases, Prefer Indexer Flags, Reject Blocklisted Torrent Hashes, Fail Downloads | Advanced filters | **Should** (blocklisted hashes, fail downloads **Must**) |
| Disable certificate validation (private IP literals only) | Self-signed indexers | **Later** |
| Global: RSS Sync Interval, RSS Release Age Limit, Max RSS Releases Per Indexer, Search Result Cache Duration, Retention, Minimum Age | RSS/search tuning | **Should** (RSS interval **Must**) |

## Settings > Download Clients

| Feature | What it does | Matinee relevance |
|---|---|---|
| Clients: qBittorrent, Transmission, Deluge, rTorrent, Vuze, Aria2, Synology DS (torrent/usenet), SABnzbd, NZBGet, NZBdav, Decypharr (torrent + usenet debrid bridge), Torrent/Usenet Blackhole | Supported clients | qBittorrent **Must**; debrid **Must** (native, not via Decypharr/rdtclient); others **Skip** |
| qBittorrent options: Category, Post-Import Category, Initial Torrent State/Add Paused, Force Start, Sequential Download, First and Last Pieces First, Save Magnet Files | Client tuning | **Must** (category, sequential, first/last). Others **Should** |
| Recent Events / Older Events priority, Client Priority | Priority | **Should** |
| Completed Download Handling: Enable Auto Import, Remove Completed Downloads (remove from client after import), Hardlink/Copy vs Move post-import behaviour | Import | **Must** |
| Failed Download Handling: Redownload, Redownload Failed from Interactive Search, Remove Failed Downloads | Failures | **Must** ✅ |
| Stalled Download Timeout (minutes) | Treat stalled downloads as failed | **Must** ✅: same as the janitor stalled rule (merge) |
| Remote Path Mappings | Path translation | **Should** |
| Search Queue Management: Backlog Search (enable, interval, max age, max concurrent), Automatic Search Retry Backoff | Throttled backfill | **Must**: maps to "non-urgent work in the download window" |
| Background Service Intervals: Disk Scan Interval, Download Monitor Poll Interval | Scheduling | **Should** |
| Seeding defaults per client | Seed goals | **Should** |

## Settings > Import Lists

| Feature | What it does | Matinee relevance |
|---|---|---|
| RSS Feed, Custom API (Tapology/Sherdog-style JSON), Calendar/iCal, UFC Schedule, Bellator Schedule, Sportarr List (sportarr.net list URL adds leagues/teams) | Discover events | **Later**: league monitoring already covers UFC |
| Per-list: enable, API key, quality profile, root folder, Monitor discovered events, Search for events on add, League/Organization filter, tags, last sync, manual sync | List options | **Later** |

## Settings > Notifications

| Feature | What it does | Matinee relevance |
|---|---|---|
| Providers: Apprise, Custom Script, Discord, Email (SMTP), Emby, Gotify, Jellyfin, Join, Kodi, Mattermost, Notifiarr, ntfy, Plex, Pushbullet, Pushover, SimplePush, Slack, Telegram, Webhook | Notifiers | ntfy/Webhook **Must**/**Should**; media-server refresh **Skip** (Matinee is the server); others **Later**. Merge with Sonarr Connect |
| Triggers: On Grab, On File Import, On Upgrade, On Rename, On Event Added, On Event Delete, On Event File Delete, On Event File Delete For Upgrade, On Health Issue, On Health Restored, On App Update, On Manual Interaction Required, On Recording Started/Complete/Failed, On EPG Sync Complete | Events | **Must**: one event bus (recording events **Skip**) |
| Media server options: Update Library, Use Partial Scan, path map (Sportarr path → server path), Kodi GUI notification | Server refresh | **Skip**: Matinee is the server |
| Tags on notifications | Per-tag alerts | **Should**: per-user subscriptions |
| ntfy priority / Pushover sounds, emergency retry | Provider options | **Should** for ntfy |

## Settings > Local Metadata and media server agents

| Feature | What it does | Matinee relevance |
|---|---|---|
| NFO files: Show NFO (tvshow.nfo per league), Episode NFO | Kodi/Jellyfin sidecar metadata | **Later**: optional export |
| Images: poster/banner per league (filenames configurable), episode thumbnails | Sidecar art | **Later** |
| Media Server Agents: Plex Custom Metadata Provider (`https://sportarr.net/plex`, Plex 1.43+), Jellyfin plugin (repository URL), Emby plugin, Kodi (local NFO) | Metadata for media servers | **Skip**: Matinee serves the library. It needs the **same metadata** natively (posters, fight-card descriptions); the household uses the Jellyfin plugin today |
| Metadata source: sportarr.net (TheSportsDB-derived; Metadata API Explorer, External IDs doc) | Leagues, seasons, events, teams, artwork | **Must**: design says TheSportsDB. Decide between sportarr.net's API (richer: parts, aliases, stable IDs) and TheSportsDB directly. Existing files carry sportarr.net IDs |
| Broken artwork fallback (bootstrap and janitor today) | Validate artwork URLs | **Must**: artwork cache with a fallback image |

## Settings > General / UI / Tags

| Feature | What it does | Matinee relevance |
|---|---|---|
| Host: Bind Address, Port, URL Base, Instance Name, Enable SSL (cert path/password, SSL port), Launch Browser on Startup | Host | Same as Sonarr (merge) |
| Security: Authentication Method (Forms / Basic / External: Authelia/Authentik/oauth-proxy / None), Authentication Required (Enabled / Disabled for Local Addresses), Username/Password, API Key, Certificate Validation | Auth | **Must** via Matinee accounts (merge) |
| Proxy: HTTP(S)/SOCKS4/SOCKS5, ignored addresses, bypass local | Proxy | **Must** (VPN proxy, merge) |
| Logging: Trace/Debug/Info/Warn/Error | Logging | **Must** ✅ (merge) |
| Analytics: Send Anonymous Usage Data (team aliases, unmatched release titles) | Crowdsourced aliases | **Skip**: no telemetry. Note that aliases improve matching, so ship an alias table |
| Updates: Branch (Main/Develop), Automatic, Mechanism (Built-in/Script/Docker) | Self-update | **Skip**: Nix/Docker managed |
| Backups: Folder, Interval, Retention | Backups | **Must** ✅ (merge) |
| UI: Theme, Timezone, Event View Mode (Spacious/Compact/Auto), date/time formats, First Day of Week, Week Column Header, Show Relative Dates, Show Event Path, Show Unknown League Items, Color-Impaired Mode, UI Language (EN/DE), Retry/Poll Backoff Cap | UI prefs | **Should** (timezone **Must**: event times shown in local time) |
| Tags: create/edit/delete, Tag Usage (custom formats, download clients, notifications, indexers, leagues) | Tags | **Must** (one tag system) |

## System

| Feature | What it does | Matinee relevance |
|---|---|---|
| System Health: errors/warnings/notices incl. orphaned events | Health checks | **Must** (merge) |
| Tasks: scheduled tasks with interval/last/next, queued commands with progress and duration | Scheduler | **Must** ✅ (merge) |
| Backup page: create/upload/restore backups, **path remap on restore** (old→new prefix), restore reports (files scanned/matched/missing), rescan library | Backup with path rewrite | **Must** ✅: path remap is useful when moving disks |
| Log Files page | Logs | **Must** (merge) |
| Updates page | Version info | **Later** |
| Support pages (in-app issue reporting to the developers) | Bug reports | **Skip**: single household |
| Setup guide (first-run wizard: library, release preferences, download source, naming) | Onboarding | **Should**: Matinee's first-run import wizard |

## IPTV DVR (alpha)

| Feature | What it does | Matinee relevance |
|---|---|---|
| IPTV sources: M3U playlist, Xtream Codes API; channels list, groups, favourites, sports-only filter | Live TV sources | **Skip**: alpha; no IPTV in household |
| EPG / TV Guide (XMLTV), EPG refresh hours, playlist refresh hours | Guide data | **Skip**: no IPTV in household |
| Recordings via FFmpeg (extra input args, custom user agent, max concurrent streams), automatic scheduling from monitored events | DVR | **Skip**: no IPTV in household |
| M3U playlist export (All / Favorites / Sports only) | Re-export to other apps | **Skip**: no IPTV in household |

## API

| Feature | What it does | Matinee relevance |
|---|---|---|
| Native API `/api/*` (frontend), documented Application API (stable integration contract), Native API reference | Control and integration | **Must** (Matinee's own API) |
| `/api/v1` Prowlarr shim and `/api/v3` Sonarr shim (Decypharr, Maintainerr, ArrControl) | Compatibility | **Skip**: those tools are being replaced |
| Metadata API Explorer (sportarr.net), External IDs, API versioning | Metadata service docs | **Must** if sportarr.net is used as the metadata source |
| Release naming standard: `{sportarr-ev-ID}` / `{sportarr-lg-ID}` token in release names; Matroska `SPORTARR` tag | Exact matching from release titles | **Must**: parse the token from release titles and files |

---

## Integration notes

1. **One acquisition engine, three media kinds.** Sonarr's series → season → episode, Radarr's movie and Sportarr's league → season → event → part all reduce to "wanted item with air date, monitored flag, profile, file(s)". Matinee should model a generic *wanted unit* (episode, movie, event part). Monitoring presets map onto per-title modes: Sonarr None and Sportarr None = **Stream**; Future/Future Events = **Follow**; All/Missing/First/Latest Season = Follow with backfill; `keep` tag = **Keep**. "Keep next N ready" replaces most Sonarr monitor presets for kids. Sportarr's per-league "Delete Events After N days" becomes the retention engine's per-title rule, not a separate setting.
2. **One release parser and decision engine** (`matinee-core`): the same quality list (both apps use identical qualities), one custom-format engine (Release Title, Language, Source, Resolution, Size or size-per-minute, Release Group, Indexer Flag, Release Type including Season Pack and sports Pack/Single Event/card part), a native **"Cached on debrid"** condition replacing the Internal-flag hack, and one rejection list combining release profiles (must/must-not), "Fail Downloads" extensions, user-rejected extensions and the design's executable/archive rules. TRaSH import is optional seed data.
3. **One quality-profile and delay-profile system** shared by TV, movies and sports, with per-league session/event-type overrides as a special case of per-title overrides. The `Any` profile ports unchanged.
4. **One tag system** spanning titles, indexers, delay/release profiles, download clients, notifications and retention (Sonarr auto-tagging rules can feed family-mode auto-allow and retention).
5. **One queue, history and blocklist** across debrid, qBittorrent and (later) Usenet. Pack import (Sonarr season packs, Sportarr multi-event packs) is one "match files in a download to wanted units with confidence" step. Manual/interactive import is shared with the first-run library adoption (Sonarr Library Import, Sportarr Library Import, Jellyfin libraries).
6. **One numbering/ID layer**: TVDB + XEM scene mapping + absolute numbering for TV; sportarr.net event IDs and `{sportarr-ev-ID}` tokens for sports; TMDB/IMDb IDs in folder names. Existing files on disk use these schemes, so the importer must read them as-is.
7. **One naming engine** with per-kind templates (Standard / Daily / Anime / Movie / Sports Event + multi-part `ptN`) and a shared token set. Keep the current on-disk layout so a Jellyfin-era library imports without renames.
8. **One notification/event bus**: Sonarr Connect triggers, Sportarr triggers and Seerr request events feed Web Push and ntfy (action buttons), plus a generic webhook. Media-server refresh connections (Jellyfin/Plex/Emby/Kodi) disappear because Matinee is the server.
9. **One scheduler**: RSS sync, refresh series/leagues (Deep Sync), backlog search (Sportarr's throttled backlog = non-urgent work inside the download window), disk scan, health, backups, recycle-bin cleanup, retention, subtitle search. All appear on one Tasks page with run-now.
10. **One health/status page** with all *arr checks (indexers, clients, root folders, paths, disk space) plus VPN/forwarded port and debrid account status. **One settings area**: General (host, auth, proxy, logs, backups), with user accounts replacing per-app Forms/Basic auth and per-user UI prefs (date format, first day of week, theme, timezone).
11. **Calendar**: one calendar and per-user iCal feed covering episodes, movie releases and sports events (with Live Now). Kid accounts see only allowed titles. It also feeds the Hearth widget.
12. **Import lists** in this household are mostly replaced by requests and Stremio catalogs. List exclusions merge with request denials.

Unverified items to check against a live Sonarr v4 instance: the exact names of "Monitor New Items", "Minimum Custom Format Score Increment" and the profile-level Language field; whether v4 exposes qBittorrent sequential/first-last options; the auto-tagging condition list; the iCal option names. For Sportarr, motorsport session type names come from metadata and were not enumerated.
