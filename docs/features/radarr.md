# Radarr (v5 / v6, with notes on v7)

Radarr is the movie member of the *arr family. It keeps a library of movies (keyed by TMDb ID), watches them for releases on indexers (RSS sync plus searches), picks a release with quality profiles and custom-format scores, hands it to a download client, then imports, renames and organises the finished file. Later it upgrades the file until a cutoff is reached. It shares most of its codebase and UI with Sonarr; the differences are movie concepts such as minimum availability (announced, in cinemas, released), collections, editions, movie-centric import lists and Discover. v5 (2023–24) brought auto tagging, release profiles in place of restrictions, a minimum custom-format score increment and the move to .NET 6/8. v6 (2025) is .NET 8 and added the RQBit client, the Simkl list, a Postgres connection string, qBittorrent API-key auth, Trusted Networks and an Allowed Hosts check, filtering by file quality and original-title search. v7 (late 2025/2026) moved to .NET 10 and added OIDC auth, a localhost auth bypass, Trakt Smart Lists and multiple audio/subtitle streams in media info. It removed Kometa metadata and the BTRFS/ZFS reflink special-casing.

Sources: the Radarr GitHub source tree on the `develop` branch (lists of ImportLists, Notifications, CustomFormats/Specifications, AutoTagging, Download/Clients, Indexers, HealthCheck, Housekeepers, FileNameBuilder tokens, ConfigService keys), GitHub release notes for 6.1–7.1, and the Servarr wiki as I know it. The wiki itself would not render for fetching. Items marked "(unsure)" were not confirmed against source.

Relevance key: **Must** (core to replacing it for this household), **Should**, **Later**, **Skip** (with a reason).

---

## Library: Movies index

| Feature | What it does | Matinee relevance |
|---|---|---|
| Movie index views | Posters, Overview and Table views of every movie in the library, with poster size and the columns shown configurable per view. | **Must**. Merge with the Jellyfin library grid; it is one library in Matinee. |
| Sort | Sort by title, year, added date, release dates (in cinemas, digital, physical), size on disk, quality profile, monitored, status, studio, path, runtime, ratings, popularity, certification, original language, tags. | **Must** |
| Filters (built-in) | Monitored only, unmonitored, missing, wanted, cutoff unmet, downloaded, released, in cinemas, announced. | **Must** |
| Custom filters | A filter builder over any movie field (quality profile, tags, genre, year, ratings, studio, collection, file quality (v6.4), language, etc.), saved by name. | **Should** |
| Jump bar / search | Letter jump bar plus search box; v6.4 header search also matches the original title. | **Must** ✅ |
| Status indicators | Badges and colours for monitored, downloaded, missing, downloading (queue %), unreleased and cutoff-unmet. | **Must** ✅. Matinee shows mode (Stream/Cache/Follow/Keep) instead of plain monitored. |
| Mass editor (select mode) | Multi-select movies, then change monitored, quality profile, minimum availability, root folder (moving files), tags (add/remove/replace) or delete them (optionally with files and a list exclusion). Bulk search and bulk "Organize/Rename". | **Must** |
| Refresh & Scan / Update all | Refreshes metadata from TMDb (via Radarr's metadata proxy) and rescans disk for every movie. | **Must** |
| RSS Sync button | Runs RSS sync right away. | **Should** |
| Search all missing / cutoff unmet | Searches indexers for every monitored missing or below-cutoff movie. | **Must** |
| Poster/fanart cache | Downloads and caches images (MediaCover), with cache busting. | **Must** ✅. Merge with Jellyfin images. |
| Table "options" | Toggle columns and the order shown. | **Later** |

## Library: Add movie

| Feature | What it does | Matinee relevance |
|---|---|---|
| Add New search | Search TMDb by title, or `tmdb:123` / `imdb:tt…` lookups; results show year, studio, ratings, whether already in the library, and whether excluded. | **Must**. Merge with catalog search and the Seerr request search. |
| Add options | Root folder, Monitor (Movie Only / Movie and Collection / None), Minimum Availability, Quality Profile, Tags, "Start search for missing movie". | **Must**. Monitor ≈ Matinee Follow/Keep mode. |
| Import existing library ("Library Import") | Scans a root folder for unmapped folders, matches each to TMDb (with manual correction), picks profile, availability and monitoring per row, then imports in bulk. | **Must** ✅. Needed for first-run import of /mnt/stuff/Media/Movies. |
| Import from Radarr DB | n/a (Matinee-specific). | **Must** ✅. Design §"Import" reads Radarr's DB/API read-only; covered elsewhere. |
| Duplicate / excluded warnings | Warns when the movie exists already or is on the import list exclusion list. | **Should** |

## Library: Movie details page

| Feature | What it does | Matinee relevance |
|---|---|---|
| Header info | Title, year, certification, runtime, genres, studio, original language, status, path, size, quality profile, monitored toggle, minimum availability, tags. | **Must** ✅ |
| Ratings | TMDb, IMDb, Rotten Tomatoes, Trakt (and Metacritic in some versions; unsure) ratings shown. | **Should** |
| Release dates | In Cinemas, Digital Release and Physical Release dates (per certification country), shown in details and the calendar. | **Must**. They drive Follow timing. |
| Alternative titles | Alternative and translated titles from TMDb, used when parsing releases. | **Must**. Needed by the parser/matcher. |
| Overview / translations | Overview in the configured Movie Info Language; translations are stored. | **Must** ✅ |
| Cast & crew | Credits with photos (links to TMDb people). | **Should**. Merge with Jellyfin people. |
| Collection link | Shows the TMDb collection and links to the collection page. | **Should** |
| External links | TMDb, IMDb, Trakt, Letterboxd, YouTube trailer, Wikipedia etc.; v6.4 shows the IDs. | **Should** |
| Trailer | Plays a YouTube trailer link. | **Later** |
| Files tab | Each movie file with relative path, size, languages, quality, custom formats + score, release group, media info (codec, audio, subs, HDR), edition; edit quality/language/release group/edition per file; delete a file. | **Must** ✅ |
| Extra files list | Subtitle, NFO and image extras attached to the movie. | **Should** |
| History tab | Grabs, imports, failures, deletions, renames and ignored events for this movie, with details and "mark as failed". | **Must** |
| Titles tab | Alternative titles with source/language. | **Later** |
| Automatic Search | Searches all enabled indexers and grabs the best acceptable release. | **Must** |
| Interactive Search | See its own section. | **Must** |
| Preview Rename / Organize | Shows the current → new file names using the naming template; apply. | **Should** |
| Manage Files | Manual import/reassign files within the movie folder (Interactive Import). | **Should** |
| Edit movie | Monitored, minimum availability, quality profile, path (move files), tags. | **Must** |
| Delete movie | Optionally delete files/folder and add an import-list exclusion. | **Must**. Deletion goes through retention or the recycle bin. |
| Refresh & Scan (single) | Refreshes metadata and rescans disk for this movie. | **Must** |

## Collections

| Feature | What it does | Matinee relevance |
|---|---|---|
| Collections page | Lists every TMDb collection that contains a library movie, with posters of all parts and which are missing. | **Should**. Ties into the family "allowed collections" rule. |
| Monitor collection | When monitored, new or missing collection parts are added automatically with the collection's root folder, quality profile, minimum availability, tags and search-on-add. | **Should**. Follow mode for a collection. |
| Collection options | Per collection: monitored, quality profile, root folder, minimum availability, search on add, tags; mass editor for collections. | **Should** |
| Refresh Collections task | Scheduled task that updates collection membership. | **Should** |
| Collection root-folder health check | Warns when a collection's root folder is missing. | **Later** |
| Collection naming tokens | `{Movie Collection}`, `{Movie CollectionThe}`, `{Movie CleanCollectionThe}` for folder names. | **Later** |

## Discover

| Feature | What it does | Matinee relevance |
|---|---|---|
| Discover page | Shows movies from enabled import lists (not yet added) plus TMDb recommendations based on the library, with an option to include or hide recommendations. | **Must**. Merge with Matinee catalog rows (trending, Stremio add-on catalogs) and Seerr Discover. |
| Add from Discover | Select one or more and add with profile, availability, monitoring and root folder. | **Must**. Same as Request/Follow. |
| Exclude from Discover | Adds to the import list exclusions so it never reappears. | **Should**. Merge with a "hide / not interested" action per user. |
| Filters/sort | Filter by list source, recommendation, year, genre, ratings, certification, etc. | **Should** |

## Wanted

| Feature | What it does | Matinee relevance |
|---|---|---|
| Missing | Monitored movies that are available (by minimum availability) but have no file; search selected or all; unmonitor selected. | **Must** ✅ |
| Cutoff Unmet | Movies whose file is below the profile's quality cutoff or custom-format score cutoff; search selected or all. | **Must** ✅. Drives upgrades (Follow mode). |

## Activity

| Feature | What it does | Matinee relevance |
|---|---|---|
| Queue | Live list of downloads from all clients: movie, quality, languages, custom formats, protocol, indexer, download client, size, time left, status, status messages (import blocked, warnings). | **Must**. Merge with the debrid and qBittorrent download views into one queue. |
| Queue actions | Remove from client, Remove and blocklist (optionally skip redownload), change category (post-import category), ignore. | **Must** |
| Manual import from queue | When import is blocked (unknown movie, sample, quality mismatch), opens Interactive Import to pick the movie, quality, language, release group and edition. | **Must** |
| Pending releases | Releases held by a delay profile appear as "pending" with time remaining; can be grabbed now. | **Should** |
| Unknown items toggle | Show/hide queue items not matched to a movie. | **Should** |
| History | Global history of events (grabbed, imported, download failed, file deleted, file renamed, ignored, import failed) with filters by event type and details (indexer, release name, client, info URL, custom-format score). | **Must**. Merge with Sonarr/Sportarr history and the Jellyfin activity log into one event log. |
| Mark as failed | From history or the queue: marks the grab failed, blocklists it and (optionally) searches again. | **Must** |
| Blocklist | Releases that failed or were rejected, never grabbed again; shows source title, quality, CF, date, indexer, message; remove single/bulk/clear. | **Must**. Merge with janitor failed/stalled rules; design already says so. |
| Torrent hash blocklisting | Torznab can reject releases whose info-hash is blocklisted while grabbing (indexer option). | **Must**. Important with debrid, where the same hash appears under many names. |

## Interactive search

| Feature | What it does | Matinee relevance |
|---|---|---|
| Release table | Each release from all indexers: protocol, age, title, indexer, size, peers (seeders/leechers), languages, quality, custom formats + total score, indexer flags, and a rejection-reasons icon. | **Must**. Add a "Cached on debrid" column. |
| Rejection reasons | Lists every decision-engine rejection (not wanted in profile, below min CF score, size, blocklisted, already in queue, delay, minimum age, retention, release profile terms, minimum seeders, hardcoded subs, availability, etc.). | **Must** |
| Grab / override grab | Grab any release, including rejected ones; override lets you pick the movie, quality, language and download client. | **Must** |
| Filtering & sorting | Filter by protocol, indexer, quality, language, rejected, seeders, CF score, size; sort any column; custom filters. | **Must** |
| Auto redownload failed (interactive) | Separate setting for whether failures of interactively grabbed releases auto-search again. | **Should** |

## Calendar & iCal

| Feature | What it does | Matinee relevance |
|---|---|---|
| Calendar views | Month, Week, Forecast, Day and Agenda views showing In Cinemas, Digital and Physical release dates, colour-coded by downloaded/missing/unmonitored. | **Must**. Merge with Sonarr/Sportarr into one calendar (also the Hearth widget). |
| Calendar options | Show/hide unmonitored, show cinema release, show cut-off-unmet icon, colour-impaired mode, full colour events; first day of week and week header format come from the UI settings. | **Should** |
| Calendar filters | Filter by monitored, tags (and custom filters). | **Should** |
| iCal feed | `/feed/v3/calendar/Radarr.ics?apikey=…` with options for past days, future days, unmonitored and tags, plus a copy link and a webcal link. | **Should**. Merge into one Matinee iCal feed for movies, TV and sports with per-user tokens. |
| Search from calendar | Click an event to see the movie and search for it. | **Should** |

## Settings > Media Management

| Feature | What it does | Matinee relevance |
|---|---|---|
| Rename Movies | Toggle renaming of imported files with the template. | **Must** |
| Replace Illegal Characters | Replace or remove characters invalid on file systems. | **Must** |
| Colon Replacement | Delete, Replace with Dash, Space Dash, Space Dash Space, or Smart replace. | **Should** |
| Standard Movie Format | File name template (see Naming tokens). | **Must**. Merge with the Sonarr/Sportarr template engine. |
| Movie Folder Format | Folder name template, e.g. `{Movie CleanTitle} ({Release Year}) {tmdb-{TmdbId}}`. | **Must** |
| Create empty movie folders | Creates folders for movies without files during a disk scan. | **Skip**. Matinee does not need empty placeholders. |
| Delete empty folders | Removes empty movie folders during disk scan or when files are deleted. | **Should** |
| Skip Free Space Check | Skip the free-space check before importing. | **Later** |
| Minimum Free Space | Refuse to import if less than N MB would be left. | **Must**. Merge with the janitor emergency floor and the disk budget. |
| Use Hardlinks instead of Copy | Hardlink from the downloads folder so seeding continues; v6.4 warns when it falls back to copy. | **Must**. Torrents must keep seeding (ratio rules). |
| Import Using Script | Run a custom script instead of move/copy/hardlink. | **Skip**. Custom hooks not needed. |
| Import Extra Files | Import matching extra files (srt, nfo, etc.) next to the movie, with a configurable list of extensions. | **Must**. Subtitles from releases; merge with the Bazarr subtitles pipeline. |
| Unmonitor Deleted Movies | When a file is deleted outside Radarr, unmonitor the movie (AutoUnmonitorPreviouslyDownloadedMovies). | **Should**. Interacts with retention: a janitor delete must not trigger a re-grab. |
| Propers and Repacks | Prefer and Upgrade / Do not Upgrade Automatically / Do not Prefer (use CFs instead). | **Must** |
| Analyse video files | Extract media info (codec, resolution, HDR, audio, subs) with ffprobe. | **Must**. Shared with the Jellyfin probe and transcode decisions. |
| Rescan Movie Folder after Refresh | Always / After Manual Refresh / Never. | **Should**. Matinee uses inotify plus a periodic scan. |
| Change File Date | None, In Cinemas date, or Physical Release date as the file mtime. | **Skip**. Cosmetic, little use. |
| Recycle Bin | Path where deleted files go instead of permanent deletion. | **Must**. Merge with the janitor; one trash for every deletion. |
| Recycle Bin Cleanup | Days before recycle-bin items are permanently removed (0 = never). | **Must** |
| Set Permissions (Linux) | chmod folder mode and chown group applied on import/rename. | **Should**. Docker/NixOS user mapping. |
| Root Folders | Add/remove library root folders with free space and unmapped folder count. | **Must**. Merge with Jellyfin libraries. |
| Remote Path Mappings | Map a download client's path to a local path (host, remote path, local path). | **Should**. qBittorrent runs in the VPN container with different mounts. |
| Import mechanism health | Warns if Completed Download Handling is off and no script is set. | **Later** |

## Naming tokens (Standard Movie Format / Folder Format)

All tokens accept separators `{Movie.Title}`, `{Movie-Title}`, `{Movie_Title}` and casing variants; prefix/suffix text inside braces is dropped when the token is empty; there is also truncation syntax (`{Movie Title:30}`) and language filter syntax (`{MediaInfo AudioLanguages:EN+DE}`, `-` to exclude).

| Feature | What it does | Matinee relevance |
|---|---|---|
| Movie tokens | `{Movie Title}`, `{Movie TitleThe}`, `{Movie CleanTitle}`, `{Movie CleanTitleThe}`, `{Movie TitleFirstCharacter}`, `{Movie OriginalTitle}`, `{Movie CleanOriginalTitle}`, `{Movie Collection}`, `{Movie CollectionThe}`, `{Movie CleanCollectionThe}`, `{Movie Certification}`, `{Release Year}` | **Must** |
| ID tokens | `{ImdbId}`, `{TmdbId}` (used as `{imdb-{ImdbId}}` / `{tmdb-{TmdbId}}` for Jellyfin/Plex matching). | **Must**. Keep the IDs in folder names, matching the existing library. |
| Edition | `{Edition Tags}` (Director's Cut, Extended, IMAX, …); Plex `{edition-…}` style is possible. | **Should** |
| Quality tokens | `{Quality Full}`, `{Quality Title}`, `{Quality Proper}`, `{Quality Real}` | **Must** |
| Media info tokens | `{MediaInfo Simple}`, `{MediaInfo Full}`, `{MediaInfo VideoCodec}`, `{MediaInfo VideoBitDepth}`, `{MediaInfo VideoDynamicRange}`, `{MediaInfo VideoDynamicRangeType}`, `{MediaInfo AudioCodec}`, `{MediaInfo AudioChannels}`, `{MediaInfo AudioLanguages}`, `{MediaInfo AudioLanguagesAll}`, `{MediaInfo SubtitleLanguages}`, `{MediaInfo SubtitleLanguagesAll}`, `{MediaInfo 3D}`, legacy `{MediaInfo Video}` / `{MediaInfo Audio}` | **Should** |
| Release tokens | `{Release Group}`, `{Custom Formats}` (CFs flagged "include in renaming"), `{Custom Format:Name}` | **Should** |
| Original | `{Original Title}` (release title), `{Original Filename}` | **Should** |
| Naming presets / examples | UI shows live example file and folder names; TRaSH recommended formats are common. | **Should** |
| Naming config health check | Warns about bad naming configs (e.g. a folder format without the year). | **Later** |

## Settings > Profiles: Quality Profiles

| Feature | What it does | Matinee relevance |
|---|---|---|
| Qualities list & order | Ordered list of qualities (and groups of equal rank) allowed in the profile; drag to reorder; groups treat members as equal. | **Must** ✅ |
| Upgrades Allowed | Toggle whether files are upgraded. | **Must** ✅ |
| Upgrade Until (cutoff) | Quality at which upgrades stop. | **Must** ✅ |
| Minimum Custom Format Score | Releases below this score are rejected. | **Must** ✅ |
| Upgrade Until Custom Format Score | Upgrades by CF score stop once reached. | **Must** ✅ |
| Minimum Custom Format Score Increment (v5+) | An upgrade must improve the score by at least N. | **Must** ✅. Covers "upgrade but never sidegrade". |
| Custom format scores | Per-profile score for each custom format (positive or negative). | **Must** ✅ |
| Language (profile) | Profile language: specific language, Any, or Original (v5 moved most language preference to CFs, but the profile still has a language setting; unsure of exact v6 behaviour). | **Must**. Merge with per-user audio language preference. |
| Clone / delete profiles | Profile management. | **Must** ✅ |

## Settings > Profiles: Delay Profiles

| Feature | What it does | Matinee relevance |
|---|---|---|
| Preferred protocol | Usenet or Torrent preferred, or only one enabled. | **Should**. Matinee's protocol order is debrid-cached, then debrid, then torrent. |
| Usenet / Torrent delay | Minutes to wait after a release first appears so better releases can show up. | **Should**. Fits the download window and Follow scheduling. |
| Bypass if Highest Quality | Skip the delay when the release is already at the top quality. | **Should** |
| Bypass if Above Custom Format Score | Skip the delay when the CF score is at or above a set minimum. | **Should**. E.g. bypass when cached on debrid. |
| Tags | Delay profiles apply by tag; the default profile applies to everything. | **Should** |
| Order | Profiles have a priority order. | **Should** |

## Settings > Profiles: Release Profiles (formerly Restrictions)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Must Contain | Terms or regex (`/…/i`) a release title must contain. | **Should**. Mostly superseded by custom formats. |
| Must Not Contain | Terms or regex that reject a release. | **Must** ✅. The executable/archive safety rules belong here or in CFs. |
| Indexer scope | Limit the profile to one indexer. | **Later** |
| Tags & enabled | Applies by tag; enable/disable. | **Should** |

## Settings > Quality (Quality Definitions)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Quality list | Built-in qualities: Unknown, WORKPRINT, CAM, TELESYNC, TELECINE, REGIONAL, DVDSCR, SDTV, DVD, DVD-R, WEBDL/WEBRip/HDTV/Bluray/Remux at 480p/576p/720p/1080p/2160p, BR-DISK, Raw-HD. | **Must** ✅. Port into the `matinee-core` parser. |
| Size limits | Min / Preferred / Max MB per minute of runtime per quality (slider, or "unlimited"); preferred size steers choice among similar releases. | **Must** ✅. 10 MB/min floor for 4K. |
| Title | Rename how a quality is displayed. | **Later** |
| Reset definitions | Restore defaults. | **Later** |

## Settings > Custom Formats

| Feature | What it does | Matinee relevance |
|---|---|---|
| Custom format editor | Named format made of conditions; a release matches when all *Required* conditions and at least one of each other condition type match. | **Must** ✅ |
| Condition: Release Title | Regex against the release title. | **Must** ✅ |
| Condition: Edition | Regex against the parsed edition. | **Should** |
| Condition: Language | Language match (incl. Original, Any; with "except language" option in v5+). | **Must** |
| Condition: Indexer Flag | Freeleech, Internal, Scene, Nuked, PTP Golden/Approved, G_DoubleUpload, etc. | **Should** |
| Condition: Source | CAM, TS, TC, DVD, TV, WEBDL, WEBRip, Bluray, etc. | **Must** ✅ |
| Condition: Resolution | 360p … 2160p. | **Must** ✅ |
| Condition: Quality Modifier | REMUX, BRDISK, RAWHD, Regional, Screener. | **Must** ✅ |
| Condition: Size | Min/max size in GB. | **Should** |
| Condition: Release Group | Regex against the parsed release group. | **Must** ✅. Group tiers (TRaSH). |
| Condition: Year | Movie year range. | **Later** |
| Negate / Required flags | Per condition: invert the match; make it mandatory. | **Must** ✅ |
| Include in renaming | Whether the CF appears in `{Custom Formats}`. | **Should** |
| Import / Export JSON | Paste or copy a CF as JSON; this is how TRaSH Guides CFs are shared (Recyclarr/Notifiarr sync them). | **Must** ✅. Import TRaSH JSON directly. Matinee can ship its own built-in CF set too. |
| Scores in profiles | Scores are assigned per quality profile (see Profiles). | **Must** ✅ |
| CF on existing files | CFs are evaluated on imported files too (filename, media info), so upgrades compare scores. | **Must**. "Already downloaded scores as cached." |
| Synthetic "cached on debrid" | Not in Radarr; Matinee extension. | **Must** ✅. Matinee-specific, keep. |

## Settings > Indexers

| Feature | What it does | Matinee relevance |
|---|---|---|
| Indexer types | Newznab, Torznab, FileList, HDBits, IPTorrents, Nyaa, PassThePopcorn, TorrentPotato, Torrent RSS Feed. | **Must** for Torznab; the rest are handled by the Matinee indexer engine (merge with Prowlarr/Jackett). Newznab: **Later** (Usenet low priority). |
| Per-indexer: Enable RSS / Automatic Search / Interactive Search | Which operations use this indexer. | **Must** |
| Per-indexer: Priority | 1–50 tie-breaker among equal releases. | **Must** |
| Per-indexer: Download client | Pin an indexer to a specific client. | **Should**. E.g. private trackers → qBittorrent only, never debrid. |
| Per-indexer: Categories / Anime categories | Torznab/Newznab categories to search. | **Must**. Merge with Prowlarr categories. |
| Per-indexer: Additional parameters, API path, API key | Feed details. | **Must** |
| Per-indexer: Minimum seeders | Reject torrents below N seeders. | **Must** |
| Per-indexer: Seed ratio / seed time | Seed goals passed to the torrent client. | **Must**. Merge with janitor ratio rules. |
| Per-indexer: Required flags | Only accept releases with certain indexer flags. | **Later** |
| Per-indexer: Multi languages | Which languages a "MULTi" release means for this indexer. | **Should** |
| Per-indexer: Reject blocklisted torrent hashes while grabbing | Checks the hash after download. | **Must** |
| Per-indexer: Tags | Indexer only used for movies with matching tags. | **Should** |
| Indexer Options: Minimum Age | Usenet minimum age (minutes). | **Skip**. Usenet low priority. |
| Indexer Options: Retention | Usenet retention days. | **Skip**. Usenet low priority. |
| Indexer Options: Maximum Size | Global max release size. | **Should** |
| Indexer Options: Prefer Indexer Flags | Prefer releases with special flags. | **Later** |
| Indexer Options: Availability Delay | Days before/after the minimum-availability date to begin searching. | **Should** |
| Indexer Options: RSS Sync Interval | Minutes between RSS syncs (0 disables; min 10). | **Must** |
| Indexer Options: Whitelisted Subtitle Tags / Allow Hardcoded Subs | Reject releases with hardcoded subs unless the tag is whitelisted or allowed. | **Must**. Kids/English: avoid foreign hardsubs. |
| Indexer health/status | Disables failing indexers with backoff; health checks for no RSS/search indexers, long-term failures, Jackett "all" endpoint. | **Must**. Merge with Prowlarr indexer health. |
| Test / Test All | Validate indexer connectivity. | **Must** |
| Prowlarr sync | Prowlarr pushes indexers into Radarr via API. | **Skip**. Matinee is its own indexer engine. |

## Settings > Download Clients

| Feature | What it does | Matinee relevance |
|---|---|---|
| Client types | Torrent: qBittorrent, Deluge, Transmission, rTorrent, uTorrent, Vuze, Flood, Aria2, Hadouken, Download Station, Freebox, RQBit (v6.4), Torrent Blackhole. Usenet: SABnzbd, NZBGet, NZBVortex, Pneumatic, Usenet Blackhole. | qBittorrent **Must**; SABnzbd/NZBGet **Later** (Usenet low priority); others **Skip** (not used). Debrid clients are native in Matinee (replaces rdtclient, which Radarr sees as qBittorrent). |
| qBittorrent options | Host/port/SSL/URL base, username/password or API key (v6.2), category, post-import category, recent/older priority, initial state (start/force/pause), sequential order, first and last first, content layout. | **Must** |
| Client priority | Rank among clients of the same protocol (round-robin at equal priority). | **Should**. Debrid → AllDebrid → qBittorrent order. |
| Remove Completed / Remove Failed | Remove from the client after import or on failure (respecting seed goals). | **Must**. Merge with janitor seeding rules. |
| Client tags | Client only used for movies with these tags. | **Later** |
| Completed Download Handling | Auto-import completed downloads (global toggle). | **Must** |
| Check for finished downloads interval | Polling interval. | **Must** |
| Auto Redownload Failed | Search again after a failed download. | **Must** |
| Failed download handling | Detects failed downloads from the client (and stalled with some clients). | **Must**. Merge with janitor stalled-download rules. |
| Client health checks | Unavailable client, client removes completed downloads, category sorting enabled (Sab/NZBGet), client root folder inside library, remote path mapping problems. | **Should** |
| Remote Path Mappings | See Media Management. | **Should** |

## Settings > Import Lists

| Feature | What it does | Matinee relevance |
|---|---|---|
| TMDb lists | TMDb List (by ID), Popular (popular/top rated/now playing/upcoming with filters for min rating, votes, certification, genres, languages), Person (cast/crew/director/producer/writer), Company, Keyword, User (watchlist/rated/recommendations/favourites; OAuth). | **Should**. Merge with catalog rows. |
| Trakt lists | Trakt List, Popular (trending, popular, anticipated, box office, most watched/played/collected, recommended), User (watchlist, watched, collection), Smart List (v7). Filters: years, rating, genres, certification, limit. OAuth. | **Should** |
| IMDb lists | IMDb list by `ls…`/`ur…` ID via Radarr's list service (RadarrList2/IMDb). Top 250 / popular availability changed over versions (unsure in v6). | **Later** |
| Plex | Plex Watchlist (plex.tv OAuth) and Plex RSS (watchlist RSS URL, incl. friends). | **Skip**. Plex not used. |
| Simkl | Simkl User list (watchlist/plan-to-watch etc.; v6.2 anime list). | **Skip**. Not used. |
| StevenLu | StevenLu popular movies list, plus a custom StevenLu-format URL. | **Later** |
| Radarr | Sync movies from another Radarr instance (by profile/tag/root folder). | **Skip**. Single instance. |
| RSS List | Generic RSS list of movies. | **Later** |
| CouchPotato | Legacy CouchPotato wanted list. | **Skip**. Obsolete. |
| Custom list (RadarrList) | JSON list URL in Radarr's format (e.g. MDBList exports). | **Later**. MDBList is popular. |
| Per-list options | Enable, Enable Automatic Add (else Discover only), Monitor (Movie Only / Movie and Collection / None), Search on Add, Minimum Availability, Quality Profile, Root Folder, Tags. | **Should** |
| List Update Interval | Hours between list syncs (min 6). | **Should** |
| Clean Library Level | When movies leave lists: Disabled, Log only, Keep and unmonitor, Remove and keep files, Remove and delete files. | **Later**. Retention owns deletion; merge with janitor. |
| Import List Exclusions | TMDb IDs that lists or Discover never add; add/remove/bulk. | **Should**. Merge with per-user "not interested" and kid deny lists. |
| List status/health | Failing-list backoff; health check when a list's root folder is missing. | **Later** |

## Settings > Connect (Notifications)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Events | On Grab, On File Import (Download), On File Upgrade, On Rename, On Movie Added, On Movie Delete, On Movie File Delete, On Movie File Delete For Upgrade, On Health Issue (+ include warnings), On Health Restored, On Application Update, On Manual Interaction Required. | **Must**. One Matinee event bus for every replaced app. |
| Push/chat targets | Apprise, Discord, Gotify, Join, Ntfy, Notifiarr, Prowl, Pushbullet, Pushcut, Pushover (TTL v6.1), Pushsafer, Signal, Simplepush, Slack, Telegram, Twitter. | Ntfy **Must** (household uses it, as screentime does); Web Push is Matinee-native (**Must**); Apprise **Later**; others **Skip** (not used). |
| Email | SMTP, Mailgun, SendGrid. | **Later** |
| Webhook | JSON POST with event payload (configurable method, headers, auth). | **Should**. Merge into one Matinee webhook system. |
| Custom Script | Run a script with event environment variables. | **Skip**. Webhook covers it. |
| Media server updates | Plex, Emby/Jellyfin (MediaBrowser), Kodi library update/notify; Synology Indexer. | **Skip**. Matinee is the media server. |
| Trakt (connection) | Adds downloaded movies to the Trakt collection. | **Later**. Merge with watched-state scrobbling. |
| Per-connection tags | Only notify for movies with matching tags. | **Should**. Merge with per-user notification preferences. |
| Metadata links | Choose which links (TMDb, IMDb, Trakt) appear in rich notifications (Discord/Telegram). | **Later** |
| Test & status | Test button; failing-notification health check. | **Should** |

## Settings > Metadata

| Feature | What it does | Matinee relevance |
|---|---|---|
| Kodi (XBMC) / Emby legacy | Writes `movie.nfo` (optionally with URL, collection name, language), fanart/poster images. | **Later**. NFO export for portability. |
| Roksbox, WDTV | Legacy device metadata. | **Skip**. Devices not used. |
| Kometa (removed v7) | Kometa metadata files. | **Skip**. Removed upstream. |
| Certification Country | Country used for certifications and release dates (Settings > Metadata in v5+). | **Must**. Drives family-mode ratings. |
| Cleanup metadata images | Removes stale images. | **Later** |

## Settings > Tags & Auto Tagging

| Feature | What it does | Matinee relevance |
|---|---|---|
| Tags | Free-form labels on movies, linking them to delay profiles, release profiles, indexers, download clients, import lists, notifications and auto tagging; the Tags page shows each tag's usage; unused tags are cleaned up by housekeeping. | **Must**. One tag system across movies/series/sports; the `keep` tag becomes Keep mode. |
| Auto Tagging | Rules that add/remove tags automatically from conditions: Genre, Keyword, Monitored, Original Language, Quality Profile, Root Folder, Runtime, Status, Studio, Tag, Year (each with negate/required); "remove tags automatically" option. | **Should**. Merge with family auto-allow rules (genre/rating) and retention rules. |

## Settings > General

| Feature | What it does | Matinee relevance |
|---|---|---|
| Host | Bind address, port, URL base, instance name, application URL (for links), SSL (port, cert path, password). | **Must** |
| Authentication | Forms (login page) or Basic; "Authentication Required": Enabled, or Disabled for Local Addresses; username/password; v7 adds OIDC and a localhost bypass. | **Must** ✅. Matinee accounts with passkeys replace this. |
| API key | Single API key (regenerate); API key validation health check. | **Must** ✅. Per-user/per-integration tokens. |
| Trusted networks / Allowed hosts (v6.4) | Restrict accepted Host headers, trust proxy IPs, CGNAT option. | **Should** |
| Proxy | HTTP(S)/SOCKS4/SOCKS5 proxy with auth, bypass list, bypass for local addresses; proxy health check. | **Must**. All indexer traffic through the VPN proxy. |
| Certificate Validation | Enabled / Disabled for local / Disabled. | **Later** |
| Logging | Log level (Info/Debug/Trace), console log level; log rotation. | **Must** ✅ |
| Analytics | Send anonymous usage data to Servarr. | **Skip**. No telemetry wanted. |
| Updates | Branch (master/develop/nightly), automatic update, mechanism (built-in/script/docker/external). | **Skip**. Nix-managed updates. |
| Backups | Backup folder, interval (days), retention (days); includes DB and config. | **Must** ✅ |
| Database | SQLite (default) or Postgres (with v6.2 connection string). | **Skip**. SQLite only. |

## Settings > UI

| Feature | What it does | Matinee relevance |
|---|---|---|
| Calendar | First day of week, week column header format. | **Should** |
| Movies | Runtime format (hours/minutes). | **Later** |
| Dates | Short/long date format, time format, show relative dates. | **Should**. Per-user locale. |
| Style | Theme (auto/light/dark), colour-impaired mode. | **Should** |
| Language | Movie info language (metadata language), UI language (localised UI). | **Must** for metadata language; **Later** for UI translations. |

## System

| Feature | What it does | Matinee relevance |
|---|---|---|
| Status / About | Version, .NET/runtime, DB version, AppData dir, startup dir, mode, uptime; disk space for every root/mount; links to wiki/Discord/donate. | **Must** ✅ (disk space); **Should** (about). Merge with the Matinee status page. |
| Health | Health check list with wiki links, e.g. root folder missing, mount read-only, download client unavailable, indexers failing, import lists failing, notifications failing, remote path mapping wrong, removed-from-TMDb movies, update available, system time off, SQLite version, app data in the install folder, recycle bin not writable, branch outdated, proxy failing, API key invalid, allowed hosts, OIDC config. | **Must**. One health system covering every component plus the VPN/qBittorrent. |
| Tasks | Scheduled tasks with interval, last/next run and "run now": Application Update Check, Backup, Check Health, Clean Up Recycle Bin, Housekeeping, Import List Sync, Messaging Cleanup, Refresh Collections, Refresh Monitored Downloads, Refresh Movie, RSS Sync. Queue tab shows running/queued commands with durations. | **Must** ✅ |
| Backup | List backups (scheduled/manual/update), create backup now, download, restore by upload. | **Must** ✅ |
| Updates | Changelog of versions, install update. | **Skip**. Nix-managed. |
| Events | In-app log of recent info/warn/error events, clearable. | **Should**. Merge with the Matinee event log. |
| Log Files | Download/view the app log and update logs, clear logs; log DB trimmed by housekeeping. | **Must** |
| Housekeeping | Daily cleanups: orphaned records (files, history, blocklist, credits, collections, extras, metadata), duplicate metadata, bad media covers, unused tags, temp update files, log DB trim, future timestamps, wrongly matched files. | **Must**. Internal; DB hygiene. |

## Monitoring & release logic (core behaviour)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Monitored flag | Only monitored movies are searched by RSS/auto search; unmonitored still keep files. | **Must**. Maps to Follow/Keep vs Stream/Cache. |
| Minimum Availability | Announced, In Cinemas, Released (digital or physical, whichever is first), plus the legacy PreDB option (removed). A release is only considered once availability is reached (± Availability Delay). | **Must**. Avoid CAM grabs before digital release. |
| Movie status | TBA, Announced, In Cinemas, Released, Deleted (removed from TMDb; health warning). | **Must** |
| RSS sync | Periodically pulls every indexer's RSS and matches new releases to monitored movies. | **Must** |
| Decision engine | Ordered specifications: quality allowed, upgrade allowed/cutoff, CF minimum and increment, size per runtime, minimum age, retention, seeders, blocklist, already queued, delay profile, release profile terms, availability, hardcoded subs, torrent seed requirements, protocol, indexer tags. Ranking: quality → CF score → protocol → indexer priority → (seeders/peers / age) → size closest to preferred. | **Must**. The ranking order is replaced by Matinee's resolution → cached → source. |
| Parsing | Release-title parser: title, year, edition, quality/source/resolution/modifier, languages, release group, hardcoded subs, proper/repack/real versions, IMDb/TMDb IDs in titles. | **Must** |
| Upgrades | Grabs a better release when quality or CF score improves and the cutoff is unmet; the old file goes to the recycle bin. | **Must** |
| Propers/repacks | Revision handling (v2, REAL, PROPER) per the Media Management setting. | **Must** |
| Import (Completed Download Handling) | Matches finished download to movie, checks quality vs existing file, samples, free space; then hardlink/copy/move, rename, extras, history. | **Must** |
| Manual / Interactive Import | Pick a folder (Wanted > Manual Import page in some versions; queue; movie Manage Files), map each file to a movie with quality/language/release group/edition, move or copy. | **Must** |
| Editions | Parses editions (Director's Cut, Extended, IMAX, …) into `{Edition Tags}` and CF Edition conditions. Radarr keeps only one file per movie, not multiple editions side by side. | **Should**. Matinee can keep the one-file-per-title rule. |
| One file per movie | Radarr stores a single file per movie (no multi-version). | **Must** to know: Matinee may choose to allow 1080p + 4K transcode-free copies (**Later**). |
| Metadata refresh | Movie metadata from api.radarr.video (TMDb proxy): titles, translations, release dates, certifications, credits, ratings, collections, images, recommendations. | **Must**. Merge with Jellyfin metadata and the catalog. |

## API

| Feature | What it does | Matinee relevance |
|---|---|---|
| REST API v3 | `/api/v3/*` for movie, moviefile, collection, calendar, queue, history, blocklist, wanted/missing & cutoff, release (search/push), release/push (external release push), command (RefreshMovie, MoviesSearch, RssSync, DownloadedMoviesScan, RenameMovie, Backup, …), qualityprofile, customformat, delayprofile, releaseprofile, indexer, downloadclient, importlist, exclusions, notification, metadata, tag, autotagging, rootfolder, remotepathmapping, config/*, health, system/status, log, backup, parse, rename, manualimport, diskspace, mediacover. OpenAPI spec published. | **Should** |
| Auth | `X-Api-Key` header or `apikey` query. | **Should**. Matinee tokens. |
| SignalR | Real-time push of entity changes (queue, movie, health, commands) to the UI. | **Must**. Matinee needs live updates (SSE/WebSocket). |
| Radarr-compatible shim | Seerr, Homepage, Notifiarr, Recyclarr, LunaSea/nzb360 and similar talk to Radarr's API. | **Later**. A small `/api/v3` compat layer eases migration (Homepage tiles, Recyclarr for TRaSH sync). |
| Release push | External tools push a release to Radarr's decision engine (`/release/push`). | **Later** |
| Parse endpoint | `/api/v3/parse?title=` shows how a title parses + CFs matched. | **Should**. Debug page for the parser. |

---

## Integration notes

- **Same as Sonarr** (shared codebase, near-identical): quality profiles and definitions, custom formats (Sonarr lacks Edition/Year conditions and has episode-specific ones), delay profiles, release profiles, indexers and indexer options, download clients and remote path mappings, Completed/Failed Download Handling, queue/history/blocklist, interactive search, tags and auto tagging, Connect events (Sonarr's are episode-based), metadata consumers, recycle bin, root folders, permissions, General/UI/System (health, tasks, backups, logs, updates, housekeeping), API v3 shape and SignalR. Matinee should build each of these **once** in `matinee-core`/server and add media-type-specific parts as small plug-ins (movie availability vs episode air dates vs sports event times). Sportarr copies the same model.
- **One quality/format engine**: a single parser + decision engine + scoring profiles used by movies, TV and sports, and for *streaming* too. The Stream-mode picker ranks streams with the same CFs, adding a "cached on debrid" CF and an "already downloaded" score. Import TRaSH CF JSON directly; profiles say per media type which CFs and scores apply.
- **One indexer layer** (Prowlarr/Jackett replaced): Radarr's per-indexer RSS/search toggles, categories, priority, seed goals, minimum seeders, tags and health become fields on Matinee's indexer records. There is no "sync to apps" step.
- **One download layer**: Radarr's download clients plus rdtclient become native debrid clients and the kept qBittorrent backend. Client priority becomes the provider order (Premiumize → AllDebrid → qBittorrent). Remove-completed and seed goals merge with the janitor's ratio and age rules, so only **one** component decides when to remove a torrent or file.
- **One deletion path**: the Radarr recycle bin, "unmonitor deleted movies", list Clean Library Level, upgrade replacement deletes and janitor retention all go through one retention/trash service with dry-run and audit history. A retention delete must not re-trigger a search unless the mode says so.
- **One notification/event system**: Radarr's Connect events, Sonarr's, Seerr's request notifications, Jellyfin's playback/activity and janitor actions all go on one event bus. Outputs are Web Push, ntfy (with action buttons), webhook and optionally Apprise/email. Per-user subscriptions replace per-connection tags. Health issues and updates go to the owner only.
- **One tag system and rule engine**: Radarr/Sonarr tags, auto tagging, janitor `keep` tag, Seerr/Jellyfin parental tags. Matinee tags plus modes (Stream/Cache/Follow/Keep) plus family auto-allow rules share one condition language (genre, keyword, rating, year, studio, language, collection, root folder).
- **One calendar + iCal**: movie release dates (cinema/digital/physical), episode air dates and sports events in one calendar view, the Hearth widget and one iCal feed with per-user tokens. Kids see only approved titles.
- **One library/metadata store**: Radarr's movie metadata (TMDb), Jellyfin's library metadata and Stremio catalog items share one title record keyed by TMDb/IMDb IDs. Discover, import lists, Seerr Discover and Stremio catalogs feed one Discover surface. Import-list exclusions merge with per-user "not interested" and parental deny.
- **Requests vs monitoring**: Seerr's request → approval → "add to Radarr with profile X" becomes approve → set mode Follow/Keep with the profile. Radarr's "Monitor: Movie and Collection" maps to Following a collection.
- **One health/status page**: Radarr health checks plus Sonarr/Prowlarr/qBittorrent/VPN/debrid account status (expiry, quota) on Matinee's status page, also exposed for Homepage.
- **One backup/log/task system**: a single scheduled-task runner (RSS sync, list sync, metadata refresh, collection refresh, housekeeping, backup, subtitles, retention), one backup covering all state, one log viewer.
- **Auth**: Radarr's single API key and forms/basic/OIDC login are replaced by Matinee accounts, roles and per-integration tokens. Only Owner can see acquisition settings; kids never see interactive search.
- **Not carrying over**: Usenet-specific options (low priority, keep the data model protocol-agnostic), media-server notifications (Matinee is the server), Plex/Simkl/CouchPotato/Radarr-sync lists, legacy device metadata, built-in updater, analytics, Postgres.
