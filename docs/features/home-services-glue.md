# Home-services media glue (Ben's own code)

The custom code in `~/src/home-services` that ties the media stack together. **media-bootstrap** (`bootstrap.py` + `jellyfin_plugins.py`) is a one-shot, idempotent setup of Sonarr, Radarr, Sportarr, Prowlarr, Jackett, qBittorrent, RDTClient, Jellyfin, Seerr and Homepage: quality profiles, custom formats, release safety rules, download clients, provider priority, libraries, notifications and shared credentials. **media-janitor** (`janitor.py` + `janitor_web.py`) is a long-running controller. It does watched/age/ratio retention, low-space emergency cleanup, failed/stalled import cleanup with blocklist and re-search, Sonarr pack recovery, TBA-title refresh, debrid cloud cleanup, Jellyfin queue repair and Sportarr artwork repair, and it serves a read-only dashboard. **debrid-cache-proxy** is a Torznab proxy that tags Premiumize-cached releases. **stremio-importer** copies the Stremio library into the Arr apps, add-only. **maintenance** (`update-containers.py`) does transactional updates with health probes, backups and rollback. **pia-vpn** handles the OpenVPN connection, PIA region and server selection, and port forwarding. **update-port.sh** pushes the forwarded port into qBittorrent. **vpn-proxy** is tinyproxy inside the VPN namespace. Also covered: the Homepage tiles and the Jellyfin Desktop Auto Crop patch. Matinee has to keep doing all of this. Everything below was read from the code. Where the README and the code differ, the code wins and the difference is noted.

Source files: `media-stack/README.md`, `media-stack/media_stack/{janitor,janitor_web,bootstrap,debrid_cache_proxy,stremio_importer,maintenance,maintenance_probes,jellyfin_plugins,api}.py`, `pia-vpn/{entrypoint.sh,select-port.sh,Dockerfile}`, `update-port.sh`, `vpn-proxy/{Dockerfile,tinyproxy.conf}`, `update-containers.py`, `container-update-policy.json`, `docker-compose.yaml`, `docker-compose.override.yaml`, `homepage/services.yaml`, `tls-proxy/nginx.conf`, `jellyfin-desktop-autocrop/*`.

---

## Janitor: core loop and global settings

| Feature | What it does | Matinee relevance |
|---|---|---|
| Two independent loops | Retention pass every `MEDIA_CLEANER_INTERVAL_SECONDS` (default 3600, minimum 60). A separate daemon thread runs failed-import cleanup, path mapping and debrid cleanup every `MEDIA_CLEANER_FAILED_IMPORTS_INTERVAL_SECONDS` (default 300, minimum 60). | **Must**. Use Matinee job-queue tasks with separate schedules (hourly retention, 5-min queue hygiene). |
| `MEDIA_CLEANER_RUN_ONCE` (default false) | Runs one pass of each loop, then exits. In run-once mode a failed retention pass exits with code 1. | **Should**. Becomes a "Run now" button / CLI `matinee janitor run`. |
| `MEDIA_CLEANER_DRY_RUN` (default **true**) | Master switch for retention deletes. In dry-run, every selection is logged as `WOULD_DELETE` and recorded as a "would delete" action. Nothing is unmonitored or deleted. | **Must**. Per-policy dry-run/shadow mode. Matinee's preview page replaces this. |
| Failed-import loop ignores retention dry-run | Failed-import cleanup is **live by default even when `MEDIA_CLEANER_DRY_RUN=true`**. It has its own `MEDIA_CLEANER_FAILED_IMPORTS_DRY_RUN` (default false). | **Must**. Keep the dry-run switches for queue hygiene and retention separate. |
| Settings validation | Startup refuses: interval <60 s, negative age/ratio, negative grace values, failed-import interval <60 s, TBA cooldown <1 min, free-percent outside (0,100), UI port outside 1–65535. | **Should**. Validate settings in the settings UI. |
| Env-bool parsing | Accepts 1/true/yes/on and 0/false/no/off. Empty means the default. Anything else is an error. | **Skip**. Env config replaced by DB settings. |
| Fail-closed exceptions | API, Key, OS, Runtime and Value errors fail the pass. The error is recorded on the dashboard and the loop retries next interval. Missing data blocks deletion instead of guessing. | **Must**. A general rule for every destructive job. |
| `MEDIA_CLEANER_VOLUME` (default `/data`) | The filesystem measured for free space (`shutil.disk_usage`). | **Must**. Per-library disk budget (DESIGN §1 "Disk budget"). |
| `MEDIA_KEEP_TAG` (default `keep`) | Tag label that protects a series, movie or league from **all** cleanup, normal and emergency. Matched case-insensitively against the Sonarr series, Radarr movie and Sportarr league tags. | **Must**. Becomes the **Keep** mode. Merge with Arr tags and Matinee per-title modes. |
| Category settings | `MEDIA_CLEANER_TORRENT_CATEGORY`=sonarr, `MEDIA_CLEANER_MOVIE_TORRENT_CATEGORY`=radarr, `MEDIA_CLEANER_SPORT_TORRENT_CATEGORY`=sportarr. A torrent must be in the expected category to be deleted or counted as eligible. | **Must**. Matinee owns categories. Keep a category check so it never touches torrents it did not add (e.g. ROMs, manual downloads in the same qBittorrent). |
| `LOG_LEVEL` | Logging level (default INFO). Format: `asctime level name: message`. | **Should**. Merge with Matinee logs page. |

## Janitor: normal (watched) retention, TV episodes

| Feature | What it does | Matinee relevance |
|---|---|---|
| Per-episode-file unit | Each Sonarr episode **file** is evaluated, not the whole series. Multi-episode files are supported: every episode in the file must pass. | **Must** |
| Watched check | Every episode in the file must be `Played` in Jellyfin **for the configured Jellyfin admin user** (`JELLYFIN_ADMIN_USERNAME`). It does **not** check all users. DESIGN.md says "watched-by-everyone", which is a change from today. | **Must**. Decide the multi-user semantics: watched by everyone, by the owner, or by whoever follows the title (Keep-next-N is per user). |
| Jellyfin episode matching | Series matched by TVDB id, then by series path. Episode matched by TVDB episode id, then season+episode number, then file path. All episodes must match, or the file is "not watched". | **Must** (internal in Matinee: one catalog, so no cross-app matching is needed). |
| Retention age | The file's `dateAdded` must be ≥ `MEDIA_CLEANER_MIN_AGE_DAYS` (default 14). An unknown date blocks deletion. | **Must** |
| Import-history requirement | Sonarr history `downloadFolderImported` events must name a download id (torrent hash) for **every** episode in the file (`history_complete`). Incomplete history blocks deletion. Uses `history/series`, falling back to a paged `history?seriesIds=`. | **Must**. Matinee records file→download linkage itself at import. |
| Torrent presence and category | Each linked hash must exist in a configured client (qBittorrent and/or RDTClient) and be in category `sonarr`. | **Must** |
| Torrent age | The torrent's `added_on` must also be older than the retention age (0 or missing counts as new). | **Must** |
| Seed ratio | Real qBittorrent torrents need ratio ≥ `MEDIA_CLEANER_MIN_RATIO` (default 2.0). Debrid (RDTClient) torrents are exempt (`ratio_required=False`). | **Must**. Per-source "ratio required" flag. |
| Active-stream protection | Skipped if the episode is now playing in any Jellyfin session (by item id or path). Also skipped if a session plays **any** item of the series that cannot be mapped to an episode. | **Must**. Matinee knows its own sessions, including Chromecast and torrent streams. |
| Keep tag | Series tagged `keep` is never cleaned. | **Must** (Keep mode) |
| `MEDIA_CLEANER_REQUIRE_ENDED` (default false) | When true, only series with Sonarr status `ended` are eligible. | **Should** |
| `MEDIA_CLEANER_NORMAL_ENABLED` (default true) | Master switch for normal retention (TV, movies, sports). | **Must** |
| Deletion procedure | 1) `PUT episode/monitor monitored=false` for the file's episodes only, so Sonarr won't re-grab. 2) `DELETE episodefile/{id}`. 3) Torrent cleanup (below). Series stays in Sonarr. Other episodes keep their monitoring. | **Must**. Unmonitor before delete. Never remove the series. Interacts with Follow/Keep-next-N. |
| Reason text | "watched and retention age reached; seed ratio reached when applicable", policy `retention`. | **Should** (UI wording) |

## Janitor: watched movie retention

| Feature | What it does | Matinee relevance |
|---|---|---|
| Same checks as TV | Watched in Jellyfin (matched by TMDB, then IMDb, then path), not streaming, no `keep` tag, file ≥14 days, Radarr import history linking file→hash (by `fileId` or `importedPath`), torrent in category `radarr`, torrent ≥14 days, ratio ≥2.0 for qBittorrent only. | **Must** |
| `MEDIA_CLEANER_MOVIES_ENABLED` (default true) | Turns movie cleanup on or off independently. | **Must** |
| Deletion | `PUT movie/editor monitored=false`, then `DELETE moviefile/{id}`, then torrent cleanup. The movie entry stays in Radarr. | **Must** |
| Never in emergency | Movies are **never** chosen by low-space cleanup, watched or not. | **Must** |

## Janitor: watched sports retention (Sportarr)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Per event-part file | Each Sportarr event file (UFC Main Card, Prelims, Early Prelims) is evaluated on its own. | **Must** |
| Checks | Same watched (Jellyfin match **by path only**), active, `keep` tag on the **league**, 14-day file age (`added`), download history, category `sportarr`, ratio rules. History: Sportarr `event/{id}/history` type `import` with `torrentHash`, matched on `destinationPath`, else a unique match on `part` name. The newest match wins. | **Must** |
| `MEDIA_CLEANER_SPORTS_ENABLED` (default true) | Turns sports cleanup on or off. | **Must** |
| Part-aware unmonitor | Before deleting, removes **only that part** from the event's `monitoredParts` (`PUT events/{id}/parts`). If no parts remain (or the part name is empty), unmonitors the whole event (`PUT events/{id} monitored=false`). The league and other events are untouched. | **Must**. Matinee's sports model needs part-level monitoring. |
| File delete | `DELETE events/{id}/files/{fileId}?blocklistAction=none` (no blocklist). | **Must** |

## Janitor: torrent and data removal rules

| Feature | What it does | Matinee relevance |
|---|---|---|
| Torrent dependency counting | Before deleting a torrent, the janitor counts every managed media file (episode, movie or sport) that links to that hash. The torrent and its data are removed only when **no remaining managed file depends on it**, so a season pack survives while any episode from it remains. | **Must** |
| Shared content-path guard | If another torrent in the **same client** has the same `content_path`, only the torrent entry is removed and the data is kept. The pass-local snapshot is updated so two sharers don't both keep their data forever. | **Must** |
| Category guard at delete time | At delete time, a torrent in a different category is kept and a warning is logged. | **Must** |
| qBittorrent delete | `torrents/delete hashes=… deleteFiles=true` (false when the path is shared). | **Must** (Matinee drives the kept qBittorrent backend) |
| RDTClient native delete | Looks up `torrentId` in `Api/Torrents`, then `Api/Torrents/Delete/{id}` with `deleteData=true`. `deleteRdTorrent` is true unless the provider copy was already removed ("Torrent deleted" error). `deleteLocalFiles` is true unless the path is shared. This bypasses RDTClient's "No Action" finished setting on purpose. | **Must**. Becomes Matinee's native debrid client: delete the local file, the provider copy and the record together. |
| Hardlink awareness | All paths sit under one `/data` (= `/mnt/stuff`) bind mount, so imports are hardlinks. Deleting the library file and the torrent data together frees the space. | **Must**. Same path mapping (DESIGN §3). |

## Janitor: low-space emergency cleanup

| Feature | What it does | Matinee relevance |
|---|---|---|
| `MEDIA_CLEANER_EMERGENCY_ENABLED` (default true) | Turns low-space cleanup on or off. | **Must** |
| `MEDIA_CLEANER_MIN_FREE_PERCENT` (default 10) | Target free percent on the media volume. Emergency runs only when below it. | **Must**. Merge with the planner's disk budget, so the planner never queues work that breaks the floor. |
| Eligible set | TV episode files and Sportarr files only (never movies). Must have size >0, episode ids (for TV), not be active and have no `keep` tag. They must be watched, or unwatched **TV** when allowed. Unwatched sports are never eligible. No age, ratio or history requirement. | **Must** |
| `MEDIA_CLEANER_EMERGENCY_ALLOW_UNWATCHED` (default true) | Lets unwatched TV episodes be deleted in an emergency. With false, the target may be unreachable. | **Must** |
| Ordering | Watched before unwatched, then oldest `last_watched` (or file date if never watched), then title. | **Must** |
| Excludes items already deleted by normal retention in the same pass | Yes. | **Must** |
| Live mode: delete one, re-measure | Deletes one file at a time, re-reads disk usage after each one, and stops when the target is reached. Logs an error if eligible files run out before that. | **Must** |
| Dry-run estimate | In dry-run, it adds up file sizes to pick the minimal prefix that would reach the target. It logs the estimated free percent afterwards, and an error if the target can't be reached. | **Must** (preview page) |
| Same deletion path as normal | Uses the same unmonitor/delete/torrent-dependency logic, with policy `emergency` and reason "low-space emergency". | **Must** |

## Janitor: dashboard (`janitor_web.py`, port 8787)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Read-only web UI | Cards: free space (meter, current vs target), deletion queue size, inventory (series/episode files/movie files/sport files and leagues/torrents/clients), last successful pass. Auto-refreshes every 10 s. | **Must**. Matinee Retention page. Use the WebSocket instead of polling. |
| Current policy grid | Shows every effective setting with its env var name (23 tiles). | **Should**. Settings page with explanations (beginner-friendly convention). |
| Queued for deletion | The exact retention and emergency queue: type, title, episode/part, policy, watched, size to reclaim, reason. A "Dry run" / "Live deletion" pill. | **Must** |
| Deletion candidates | Every episode, movie and sport file with size, watched state, normal-eligible flag, the list of **blocking reasons**, and emergency rank. Sorted eligible first, then by emergency rank. | **Must**. "Why isn't this deleted?" explanations. |
| Recent cleanup actions | Deleted / would-delete history, persisted across restarts and capped at 100. | **Must**. Merge with Matinee's unified activity/history log. |
| Recent logs | The last 200 service log lines, captured by a log handler. | **Should**. Merge with Matinee logs page. |
| State persistence | Atomic JSON at `MEDIA_CLEANER_STATE_PATH` (`/runtime/janitor-status.json`) with `schema_version`, service status, pass start/finish/success times, last error, space, inventory, queues, actions and logs. | **Should**. Store in SQLite instead. |
| No delete button | On purpose: only the dry-run flag turns on deletion. | **Should**. Matinee may add "delete now" or "protect" actions, but the preview must stay accurate. |
| Basic auth | `MEDIA_CLEANER_UI_USERNAME/PASSWORD` (shared login, default admin/admin). HMAC constant-time compare. | **Skip** (Matinee accounts) |
| `/health`, `/api/status` endpoints | Health is used by the Docker healthcheck and the maintenance probe. Status is JSON. | **Must**. Matinee health/status API. |
| `MEDIA_CLEANER_UI_ENABLED/HOST/PORT` | Turns the listener on or off and sets its bind address. | **Skip** |

## Janitor: failed / stalled download cleanup (Sonarr + Radarr queues)

> Decided 2026-12-01 (Ben): the janitor's queue clean-up is not ported. It patches over the *arr queue, which Matinee doesn't have: Matinee's own downloads never wait for a person (phase 7c), so the Arr-specific mechanics below are **Skip**. The rules themselves (dangerous files at once, grace periods, dead-mount guard, no unpacker, blocklist + one re-search) stay **Must** as built-in behaviour of 7c. Retention and emergency clean-up are phase 8.

| Feature | What it does | Matinee relevance |
|---|---|---|
| `MEDIA_CLEANER_FAILED_IMPORTS_ENABLED` (default true) | Master switch. | **Skip** (replaced by Matinee's own queue, 7c) |
| Queue scan | `GET queue?pageSize=1000`, including unknown series/movie items. Sonarr also includes series and episode. | **Skip** (replaced by Matinee's own queue, 7c) (Matinee's own download queue) |
| Terminal reasons (completed + warning/error status) | Message fragments matched: "found potentially dangerous file", "found executable file", "found archive file", "automatic import is not possible", "unable to determine if file is a sample", "no files found are eligible for import", "one or more episodes expected in this release were not imported or missing from the release" (partial pack), "was not found in the grabbed release" (grab mismatch). | **Must** (7c, built in). Matinee's import engine should produce these states natively: dangerous, archive, sample-unknown, nothing importable, partial pack, wrong episode. |
| Dangerous payload is immediate | Dangerous or executable files skip the grace period **and** the TBA exemption. | **Must** (7c, built in) |
| Grace period | Other reasons must be older than `MEDIA_CLEANER_FAILED_IMPORTS_GRACE_MINUTES` (default 15), measured from the queue item's `added`. No reliable age means no action. | **Must** (7c, built in) |
| Stalled downloads | `trackedDownloadState=downloading` with "stalled with no connections". The janitor tracks first-seen time per (service, download id) and acts after `MEDIA_CLEANER_STALLED_DOWNLOAD_GRACE_MINUTES` (default 10). The timer resets when the stall clears. | **Must** (7c, built in). Also covers uncached debrid / swarm-less torrents (an uncached 4K that never arrives). |
| Empty-import classification | For "nothing eligible", partial/mismatch and archive reasons, it inspects the download path: **has video** / **no video** / **empty** / **missing** / **unknown** / **unreadable**. No video (only junk files) is removed **immediately**. Has video, empty or unknown waits out the grace. | **Must** (7c, built in) |
| Dead-mount guard | If the path is missing **and** its parent is missing or empty (or there is an OSError), the mount is treated as broken. The janitor logs an error and does **not** touch the item, so an outage never blocklists the whole queue. | **Must** (7c, built in) |
| Archive handling | An archive ("found archive file") counts as junk, but **keeps** the TBA hold. There is no unpacker by design. | **Must** (7c, built in). Never add an unpacker. |
| TBA exemption | A non-dangerous failure with "episode has a tba title and recently aired" is left alone (the TBA refresh handles it). | **Must** (7c, built in) |
| Deduplication | Items are grouped by download id (season packs, multi-file). Search ids are merged across the group. | **Must** (7c, built in) |
| Remove + blocklist | `DELETE queue/{id}?removeFromClient=true&blocklist=true&skipRedownload=false&changeCategory=false`. | **Must** (7c, built in) (Matinee blocklist) |
| Stale client fallback | On HTTP 400/500 (Arr can't reach the saved client), it retries with `removeFromClient=false` and then removes the torrent directly from the matching client by name and hash. | **Should** (internal in Matinee, but keep "blocklist even if the client is down") |
| RDTClient double-delete | After a successful Arr removal of an RDTClient item, it also calls the native RDTClient delete, because the qBit-compat delete follows the finished action. | **Skip** (replaced by Matinee's own queue, 7c) (native debrid delete) |
| Replacement search | After cleanup, starts **one** deduplicated `EpisodeSearch` (episode ids) or `MoviesSearch` (movie ids) per service. If there are no ids, it logs a warning and leaves normal monitoring in place. | **Must** (7c, built in) |
| Partial-pack search scope | For partial or mismatch reasons, episodes that already have a file are dropped from the re-search. | **Must** (7c, built in) |
| Other warnings left alone | Non-terminal warnings, active non-stalled downloads and items without a reliable age are not touched. | **Must** (7c, built in) |
| Sports not covered | The failed-import loop handles Sonarr and Radarr only, **not Sportarr**. | **Should**. Matinee's unified queue covers sports too (an improvement). |

## Janitor: Sonarr blocked-pack recovery

> Decided 2026-12-01 (Ben): the janitor's queue clean-up is not ported. It patches over the *arr queue, which Matinee doesn't have: Matinee's own downloads never wait for a person (phase 7c), so the Arr-specific mechanics below are **Skip**. The rules themselves (dangerous files at once, grace periods, dead-mount guard, no unpacker, blocklist + one re-search) stay **Must** as built-in behaviour of 7c. Retention and emergency clean-up are phase 8.

| Feature | What it does | Matinee relevance |
|---|---|---|
| Trigger | Queue groups whose reason is partial pack or grab mismatch, not dangerous, and older than the grace period. | **Skip** (replaced by Matinee's own queue, 7c) |
| Fully-imported check | If every queued episode already has an on-disk file of non-zero size, the stale queue entry is dismissed (`removeFromClient=false, blocklist=false, skipRedownload=true`). No blocklist, no delete, no search. | **Skip** (replaced by Matinee's own queue, 7c) |
| Manual-import recovery | Calls `manualimport?folder=…&downloadId=…&filterExistingFiles=true`. A file is accepted only if: its only rejection is "not found in grabbed release"; it maps to exactly one episode, in this queue, with no file yet; the series and download id match; the filename has an exact `SxxEyy` matching the episode; it is inside the download folder; it has a video extension; size >0; and it has quality and languages. Ambiguous (duplicate) matches are dropped. | **Skip** (replaced by Matinee's own queue, 7c). Matinee's importer should do this natively: trust exact SxxEyy over the grabbed-release episode list. |
| Copy mode | `ManualImport` with `importMode=copy` (hardlink/copy, keeps the download seeding). | **Skip** (replaced by Matinee's own queue, 7c) |
| Command tracking | Remembers the command id per download. While it is queued or started, cleanup is deferred ("never delete files underneath a running import"). Each download is tried at most once. | **Skip** (replaced by Matinee's own queue, 7c) |
| Unreadable or API error means preserve | An unreadable path or API/OS errors defer the item instead of cleaning it. | **Must** (7c, built in) |
| Dry-run suppression | Failed-import dry-run also suppresses recovery imports and dismissals. | **Should** |

## Janitor: TBA-title refresh

> Decided 2026-12-01 (Ben): the janitor's queue clean-up is not ported. It patches over the *arr queue, which Matinee doesn't have: Matinee's own downloads never wait for a person (phase 7c), so the Arr-specific mechanics below are **Skip**. The rules themselves (dangerous files at once, grace periods, dead-mount guard, no unpacker, blocklist + one re-search) stay **Must** as built-in behaviour of 7c. Retention and emergency clean-up are phase 8.

| Feature | What it does | Matinee relevance |
|---|---|---|
| `MEDIA_CLEANER_TBA_REFRESH_ENABLED` (default true) | Turns the refresh on or off. | **Skip** (replaced by Matinee's own queue, 7c) |
| Behaviour | For completed Sonarr queue items held with "episode has a TBA title and recently aired", it sends `RefreshSeries` for that series. Sonarr's 1-minute completed-download check then imports once the real title appears (worst case ~6 min instead of the 12 h metadata refresh). | **Skip** (replaced by Matinee's own queue, 7c). Matinee: refresh episode metadata on demand when an import is waiting on a TBA title, or allow import with a placeholder title and rename later. |
| Cooldown | One refresh per series per `MEDIA_CLEANER_TBA_REFRESH_COOLDOWN_MINUTES` (default 15). Several held items for one series cause one refresh. | **Skip** (replaced by Matinee's own queue, 7c) |

## Janitor: download path mapping

> Decided 2026-12-01 (Ben): the janitor's queue clean-up is not ported. It patches over the *arr queue, which Matinee doesn't have: Matinee's own downloads never wait for a person (phase 7c), so the Arr-specific mechanics below are **Skip**. The rules themselves (dangerous files at once, grace periods, dead-mount guard, no unpacker, blocklist + one re-search) stay **Must** as built-in behaviour of 7c. Retention and emergency clean-up are phase 8.

| Feature | What it does | Matinee relevance |
|---|---|---|
| qBittorrent `/downloads` mapping | Each pass makes sure Sonarr and Radarr have a remote path mapping from `QBITTORRENT_REMOTE_DOWNLOAD_PATH` (`/downloads/`) to `QBITTORRENT_LOCAL_DOWNLOAD_PATH` (`/data/Downloads/`) for the host of the client named "qBittorrent via PIA". This covers grabs saved outside category paths. In dry-run it only logs `WOULD_MAP`. | **Skip** (replaced by Matinee's own queue, 7c). Matinee needs remote→local path mapping for qBittorrent (its container sees `/downloads` and `/data`). |

## Janitor: debrid cloud storage cleanup (RDTClient)

| Feature | What it does | Matinee relevance |
|---|---|---|
| `MEDIA_CLEANER_DEBRID_CLEANUP_ENABLED` (default true) | Turns the cleanup on or off. | **Must** |
| Finished provider copies | For RDTClient entries with `rdStatus=4` (finished), a completed time and no error, that completed at least `MEDIA_CLEANER_DEBRID_CLEANUP_GRACE_MINUTES` (default 60) ago, and are **not in any Sonarr/Radarr queue**: delete the provider copy only (`deleteRdTorrent=true`). The local entry and files stay for retention. | **Must**. "Delete cloud copy after import" (DESIGN §8). A partly imported pack keeps its cloud copy while it is still queued. |
| Provider-full refusals | Entries with no `rdId` and the error "your space is full" are removed (record only). Without this there is one dead entry per release while the provider is full. | **Must**. Also surface "debrid storage full" as a health warning. |
| Orphaned entries | Unfinished entries whose provider copy was removed ("Torrent deleted"), for example after an Arr queue removal, are removed with their local files. Finished ones with the same error are kept (they hold imported data). | **Must** |
| Dry-run logs | `WOULD_REMOVE_PROVIDER_COPY`, `WOULD_REMOVE_REFUSED_ENTRY`, `WOULD_REMOVE_ORPHANED_ENTRY` under the failed-import dry-run. | **Should** |
| Enable flags | `PREMIUMIZE_RDTCLIENT_ENABLED` (set when `PREMIUMIZE_API_KEY` is non-empty), `ALLDEBRID_RDTCLIENT_ENABLED`, `*_RDTCLIENT_URL`, `RDTCLIENT_USERNAME/PASSWORD`. | **Skip** (native debrid config) |

## Janitor: library self-repair

| Feature | What it does | Matinee relevance |
|---|---|---|
| Jellyfin playback-queue repair | Each pass compares every physical episode (has a Path) per series with `Shows/{id}/Episodes`. If any are missing (a series key changed after a Sportarr/metadata refresh, and clients show "Unable to find a valid media source"), it starts a recursive `Items/{id}/Refresh` (Default modes, no replace). It polls up to 10×0.5 s and logs repaired or pending. | **Later**. Jellyfin-specific bug. Matinee's lesson: a metadata re-identify must re-key children atomically. Add a library consistency check job. |
| Sportarr league artwork repair | Each pass checks each league's `logoUrl` with a ranged GET (status <400 and `image/*`). If it is broken, it falls back to poster, then banner, and writes the result straight to `sportarr.db` (the API ignores image fields). | **Should**. Matinee: verify remote artwork, cache it locally, fall back to other images from the same record. |

## Debrid cache proxy (`debrid_cache_proxy.py`, port 9697)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Transparent Torznab proxy | Sonarr and Radarr reach Prowlarr through it (Prowlarr app `prowlarrUrl` = proxy). Every method is forwarded with hop-by-hop headers stripped. Only `GET /<id>/api?t=search/tvsearch/tv-search/movie/movie-search` with a 200 response is annotated. Unparseable bodies pass through. It returns 502 "upstream unavailable" on connection errors. Upstream timeout 180 s (`DEBRID_CACHE_PROXY_UPSTREAM_TIMEOUT_SECONDS`). | **Must** (as native logic). The instant-availability check is built into the decision engine (DESIGN §8). |
| Cached tag | A release Premiumize has cached gets Torznab `tag=internal`, which Sonarr calls the "Internal" flag and Radarr "G Internal". Any upstream `internal` tag on an **uncached** release is **stripped**, so the flag means "cached" only. | **Must**. Matinee: a first-class `cached_on_<provider>` attribute, not a hijacked flag. |
| Title extension stripping | Strips a trailing `.mkv/.mp4/.m4v/.avi/.wmv/.ts` from indexer titles so an uncached release can't match the "Already downloaded" file-name format. | **Must** (concept: the library-file bonus must apply only to files on disk) |
| Inline hash discovery | Reads the info hash from the `infohash` attr, a `magneturl` attr, or a magnet link/enclosure. Accepts hex-40 or base32-32 (converted to hex). | **Must** |
| Link→hash resolution | For releases without a hash, it follows the download URL (up to 4 redirects, never fetching a magnet), reads up to 8 MiB of `.torrent`, and takes the SHA-1 of the bencoded `info` dict. | **Must** |
| Hash store | SQLite `hashes(key=GUID or URL, hash, updated)` at `DEBRID_CACHE_PROXY_DB`. Failures are stored empty and retried after `DEBRID_CACHE_PROXY_FAILURE_TTL_SECONDS` (6 h). Entries unused for 180 days are pruned at startup. | **Must** |
| Resolve budget | A search waits up to `DEBRID_CACHE_PROXY_RESOLVE_BUDGET_SECONDS` (40) for pending resolutions. The rest are treated as uncached and keep resolving in the background for the next search. Per-fetch timeout 20 s. Worker pool 8 (`DEBRID_CACHE_PROXY_WORKERS`). The same pending future is shared by concurrent searches. | **Must** |
| Premiumize cache check | `GET https://www.premiumize.me/api/cache/check?apikey=…&items[]=…` in batches of 50. Results are kept in memory: cached for 6 h (`DEBRID_CACHE_PROXY_CACHED_TTL_SECONDS`), uncached for 15 min (`…_UNCACHED_TTL_SECONDS`, 900). Check timeout 20 s. Failures or refusals leave the result unknown (treated as uncached). | **Must**. Generalize per provider (AllDebrid, Real-Debrid, TorBox). |
| Logging | Per search: "indexer N: X results, Y hashed, Z cached (t s)". | **Should** (search diagnostics on the interactive search page) |
| Health | `/__debrid_cache_proxy/health` → "ok". Used by the Compose healthcheck. bootstrap waits for it. | **Should** |
| Disabled without key | With an empty `PREMIUMIZE_API_KEY`, it passes everything through unchanged. | **Should**. Ranking still works with cache score 0. |
| Sportarr not proxied | Sportarr talks to Prowlarr directly, so sports releases get no cached bonus. | **Should**. Matinee: apply cached ranking to sports too. |

## Quality profile and custom-format ranking (bootstrap)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Shared `Any` profile | `MEDIA_QUALITY_PROFILE` (default `Any`) is used by Sonarr, Radarr, Seerr requests and the Stremio import. | **Must**. One default profile in Matinee. |
| Pre-flatten 4K enablement | Before it is flattened, all non-remux 2160p qualities are allowed. The cutoff is `MEDIA_QUALITY_CUTOFF` (default `WEB 2160p`). Upgrades are allowed. | **Must** |
| Radarr WEB-2160p first | The Radarr item order puts other 4K tiers above 1080p and WEB 2160p on top, so Blu-ray and Remux 4K stay as fallbacks. | **Must** |
| Flattening | All allowed qualities are folded into one group, "All allowed (ranked by custom formats)" (id 1000), which is the cutoff. Disallowed qualities stay outside (rejected). Ranking then comes entirely from custom-format scores. | **Must** (Matinee scores directly. No need for the flatten trick.) |
| Resolution scores | 2160p 4,000,000; 1080p 3,000,000; 720p 2,000,000; SD (480/540/576p) 1,000,000. | **Must** |
| Cached score | `Cached on Premiumize` (indexer flag) +100,000. That is more than all source scores combined and less than one resolution step. Order: cached 4K > uncached 4K > cached 1080p > uncached 1080p … The score is 0 when Premiumize is disabled. The legacy name "Cached on Premiumize or already downloaded" is migrated. | **Must** |
| Already-downloaded score | `Already downloaded`: the file name ends in a video extension **and** NOT the cached flag, also +100,000. Files on disk score as cached, so they upgrade to a higher resolution but never sidegrade to a cached copy of the same quality. | **Must** |
| Source scores, Sonarr | Blu-ray 300, WEB (Web, WebRip) 200, HDTV 100, DVD 50. | **Must** |
| Source scores, Radarr | Blu-ray 300, WEB (WEBDL, WEBRIP) 250, HDTV (TV) 100, DVD 50. Low-grade source (CAM/TELESYNC/TELECINE/WORKPRINT) −5,000,000. Low-grade release (REGIONAL/SCREENER/BRDISK modifier) −5,000,000, so a cached 4K CAM loses to an uncached 720p WEB. | **Must** |
| Combined format | Radarr `Blu-ray 2160p` −100, so 4K Blu-ray (200) ranks below 4K WEB (250). | **Must** |
| Cutoff format score | cached + 2160p + WEB (Sonarr 4,100,200; Radarr 4,100,250): upgrades stop at a cached WEB 2160p. | **Must** |
| Min format score | −10,000,000, so low-grade releases stay a last resort and only executables fall below. `minUpgradeFormatScore` = 1. | **Must** |
| Executable format (Radarr) | Custom format "Reject executable releases" (release-title regex, required) scored −100,000,000. | **Must**. Merge with the release safety rules. |
| 4K minimum size | Lowers (never raises) every 2160p quality definition's `minSize` to 10 MB/min, because Sonarr's 35 MB/min default rejected normal HEVC 4K WEB. Radarr has no floor. | **Must** |
| Idempotent upserts | Profiles and formats are matched by name and updated in place. Formats always have `includeCustomFormatWhenRenaming=false`. | **Should** (Matinee migration/import) |
| `MEDIA_QUALITY_CUTOFF` skip once flattened | When the profile is already flattened, the cutoff-based reconfiguration is skipped. GUI edits stay authoritative. | **Should** |

## Release safety rules

| Feature | What it does | Matinee relevance |
|---|---|---|
| Dangerous extensions | Executables: bat, cmd, exe, lnk, ps1, scr, sh, vbs. Archives: 7z, arj, cab, lzh, rar, zip, zipx. Archives are rejected outright (no unpacker, by policy). | **Must** |
| Title regex | `(?i)(?:^\|[\s._-])(?:ext…)(?:$\|[\s._-])`. Any of space, dot, underscore or dash counts as a separator. The extension must end the title or be followed by a separator (so `.sh` doesn't match `.Shadows`). | **Must**. Port this exact regex with its test vectors. |
| Sonarr release profile | "Reject executable releases", `ignored: ["/regex/"]` (slash-wrapped so it is compiled as a regex, with inline `(?i)`), all indexers, no tags. | **Must** (merged into the decision engine) |
| RDTClient file filter | After the provider reveals the real file list: `(?i)\.(?:all of the above\|com\|msi)$` (literal dot, end anchor) via `Integrations:Default:ExcludeRegex`. `com` and `msi` are only checked on file names, not titles (to avoid `www.Torrenting.com` false hits). | **Must**. Re-check the real file list after the debrid/torrent metadata arrives (DESIGN §6). |
| Janitor backstop | Dangerous payloads already in the queue are removed immediately (see the failed-import section). | **Must** |

## Download clients, categories and provider priority

| Feature | What it does | Matinee relevance |
|---|---|---|
| qBittorrent categories | `sonarr`→`/data/Downloads/sonarr`, `radarr`→`/data/Downloads/radarr`, `sportarr`→`/data/Downloads/sportarr` (`*_DOWNLOAD_PATH`). Created or updated through the WebUI API. Directories are made writable (`MEDIA_UID/GID` 1000, mode 0775). | **Must**. Matinee owns categories (could be `matinee-tv`, etc.). Keep paths under `/data`. |
| qBittorrent credentials migration | Logs in with the shared login. If that fails and `QBITTORRENT_LEGACY_*` creds work, it sets `web_ui_username/password` through `setPreferences`. Handles qBittorrent 5.2's 204/401 and older "Ok."/"Fails." responses. | **Should** (qBittorrent login handling in `matinee-qbit`) |
| Arr qBittorrent client | Name "qBittorrent via PIA", host `pia-vpn:8080`, initialState 0 (start), `removeCompletedDownloads=false` (the janitor owns removal), `removeFailedDownloads=true`. | **Must** (policy: never auto-remove completed. Retention decides.) |
| RDTClient instances | Premiumize (provider id 2, `rdtclient-premiumize:6500`, mapped `/data/Downloads/debrid-premiumize`) and AllDebrid (provider id 1, `/data/Downloads/debrid-alldebrid`, **disabled in compose**). Each is enabled only if its API key is set. On error or with no key, the client is removed from Sonarr, Radarr and Sportarr. | **Must** (native Premiumize). AllDebrid is **Later**. |
| RDTClient settings | DownloadPath `/data/downloads`, MappedPath per provider, categories `sonarr,radarr,sportarr`, FinishedAction 2 (remove the provider copy after the local download), HostDownloadAction 0, ExcludeRegex (above). It pre-creates the category dirs because Arr checks the path before any download. It validates the account through `Api/Settings/Profile`. | **Must** (behaviour carried into the native client) |
| Provider priority | Premiumize priority 1, AllDebrid 2, qBittorrent 50 when any debrid client is configured (else 1). Applied in Sonarr, Radarr and Sportarr. | **Must**. Provider order Premiumize → AllDebrid → qBittorrent (DESIGN §8). Combine with the cached-first score: uncached releases also go to Premiumize first. |
| Hardlink-friendly layout | Downloads and library share one mount (`/mnt/stuff` → `/data` in qBittorrent, Sonarr, Radarr, Sportarr, Jellyfin and the janitor). | **Must** |
| Usenet | Not configured anywhere (no Newznab indexers or Usenet clients). | **Skip** (Usenet low priority) |

## Indexers: Jackett → Prowlarr sync and qBittorrent search

| Feature | What it does | Matinee relevance |
|---|---|---|
| Jackett media-feed import | Reads Jackett `t=indexers&configured=true`. Keeps indexers whose caps include category 2000 (Movies) or 5000 (TV), so ROM/game-only feeds are ignored. Each becomes a Prowlarr "Generic Torznab" indexer named `Jackett - <title>`, pointing at `jackett:9117/api/v2.0/indexers/<id>/results/torznab`, with the Standard app profile, seedRatio 2.0 and preferMagnetUrl true. | **Must** (import existing indexers at migration). Matinee's Cardigann engine replaces both. |
| Indexer pruning | Removes `Jackett - *` indexers no longer configured in Jackett, and removes indexers that fail to add (unavailable). | **Should** (indexer health: auto-disable failing ones) |
| Schema reuse | Reuses an installed Torznab definition as a template to avoid repeated `indexer/schema` fetches (Prowlarr refreshes its catalog there). | **Skip** (Prowlarr quirk) |
| Timeouts | Jackett API timeout 120 s (`JACKETT_API_TIMEOUT`), Prowlarr 60 s (`PROWLARR_API_TIMEOUT`). | **Should** (generous per-indexer timeouts) |
| Prowlarr applications | Sonarr and Radarr with `fullSync` (callback = debrid-cache-proxy when Premiumize is on). Sportarr is added as a Prowlarr "Sonarr" application named "Home Services Sportarr" (Prowlarr-compatible API). | **Skip** (internal in Matinee) |
| qBittorrent Jackett search plugin | Installs the official `jackett.py` search plugin pinned to commit 474d2f9…, version 4.10, sha256 9718e87…. Config: Jackett API key, `thread_count` 20, `tracker_first` true, URL `jackett:9117`. Waits up to 30 s for the checksum to match, then enables it. | **Should**. A manual "search all indexers" page in Matinee's torrent UI replaces the qBittorrent search tab. |
| Prowlarr/qBittorrent inside VPN | Prowlarr and qBittorrent share the `pia-vpn` network namespace. Jackett does **not** (it runs on the normal bridge). | **Must**. Matinee sends all indexer traffic through vpn-proxy (a stronger rule than today's Jackett setup). |

## Sportarr / UFC setup

| Feature | What it does | Matinee relevance |
|---|---|---|
| UFC league | Adds or updates the UFC league (TheSportsDB search `leagues/search/UFC`): monitored, `monitorType=Future`, quality profile `SPORTARR_QUALITY_PROFILE` (default "WEB-2160p (Alternative)": 4K preferred, 1080p fallback), root `/data/Media/Sports`, no missing or cutoff-unmet search, `retentionDays` 0, `allowHighlights` false, `applyMonitoredPartsToEvents` true. | **Must** |
| Monitored parts | `SPORTARR_UFC_MONITORED_PARTS` (default "Main Card"). | **Must** |
| Event types | `SPORTARR_UFC_EVENT_TYPES` (default "PPV,FightNight"). | **Must** |
| Today's event fix | Events dated today are monitored with those parts and searched once (`SPORTARR_UFC_SEARCH_TODAY`, default true), because date-only events miss Sportarr's strictly-future check after midnight. "No release yet" is normal, and RSS continues. | **Must** (Matinee: compare event dates in local time with an all-day window) |
| League artwork validation | Tries strLogo, strBadge, existing logo, strPoster, existing poster, strBanner, existing banner, and picks the first that answers as an image. | **Should** |
| Sportarr media settings | renameFiles, renameEvents, enableMultiPartEpisodes, useHardlinks on. `unmonitorDeletedEvents` false. Log level `warning`, because info logs leak API keys. | **Should** (rename + hardlink defaults. Never log secrets.) |
| Sportarr auth workaround | Pads the password to 6 characters for the API, then writes a real PBKDF2-SHA512 hash (10,000 iterations, 16-byte salt, 32-byte key) into `config.xml` and `sportarr.db`, so the shared short password works. | **Skip** (Sportarr-specific) |
| Sports library in Jellyfin | "Sports" library (tvshows type) at `/data/Media/Sports`, with the Sportarr metadata plugin (`SportarrApiUrl`, `IncludeDateInEpisodeTitles` true, `ImageCacheHours` 24, debug off). | **Must** (sports library with dated titles from TheSportsDB) |

## Jellyfin setup

| Feature | What it does | Matinee relevance |
|---|---|---|
| Startup wizard automation | Culture en-US, metadata country US, language en. Admin user from the shared login (or a generated 32-byte password at `/runtime/jellyfin-admin-password`, 0600). Remote access on, UPnP off. | **Should** (Matinee first-run: owner account, locale/metadata defaults) |
| Libraries | TV (tvshows, `/data/Media/TV`), Movies (`/data/Media/Movies`), Sports (tvshows, `/data/Media/Sports`). Created if missing, then a refresh. | **Must** |
| No music library | On purpose: a music library over `/data/Music` imported ~290k items and slowed every client's home screen. | **Must**. Matinee must not scan music (Kog/Earshot own it). |
| API key | "Home Services Automation", created if missing. | **Skip** |
| Arr → Jellyfin refresh notifications | Sonarr and Radarr "MediaBrowser" connection "Jellyfin library refresh" (`updateLibrary` true, `notify` false) on download, upgrade, rename, and series/movie delete, file delete and delete-for-upgrade. Sportarr "Jellyfin" notification with partial scan, also on event delete and file delete. | **Must** (concept: library updates instantly on import/delete. Internal event bus in Matinee.) |
| Jellyfin plugins | Installed **while Jellyfin is stopped** (one-shot container before Jellyfin starts): Jellyfin Enhanced, File Transformation and Sportarr. Each is picked by ABI match to `JELLYFIN_VERSION` (10.11.11; Sportarr allows an older minor). md5/sha256 checksums are verified, zips extracted safely (no absolute or `..` paths), old versions removed and ownership fixed. | **Skip** (no Jellyfin). The lesson for Matinee's Stremio add-ons and Cardigann definitions: pin versions and verify checksums. |
| Jellyfin Enhanced config | Seerr search results and request buttons inside Jellyfin Web. 4K requests off. URL mappings (external, localhost, 127.0.0.1). Auto-import users. Trigger a Seerr scan on item added. Arr links to Sonarr/Radarr. | **Must** (concept: search shows library and requestable titles together with a Request button. Built into Matinee.) |
| Jellyfin version pin | Server held at the plugin-compatible ABI by image digest. | **Skip** |
| `/dev/dri` passthrough | VAAPI hardware transcoding. | **Must** (Matinee transcoding on the 7900 XTX) |

## Seerr (requests) setup

| Feature | What it does | Matinee relevance |
|---|---|---|
| Jellyfin auth | Initializes Seerr with the Jellyfin admin login (serverType 2). `mediaServerLogin` true. Imports **all** Jellyfin users. | **Must** (import Seerr and Jellyfin users and request history on first run, DESIGN §2) |
| Sonarr/Radarr servers | One default instance each, named "Home Services", using the `Any` profile, root folders TV and Movies, `is4k` false, season folders on, `monitorNewItems=all`, `preventSearch` false (requests **search immediately**), `tagRequests` false, anime series type "anime", Radarr `minimumAvailability=released`, external URLs for links. | **Must**. An approved request means Follow plus an immediate search. |
| No separate 4K server | One 4K-preferring instance, so a separate 4K request button is disabled. | **Must** (no 4K/HD split) |
| Library sync | Syncs Jellyfin libraries (POST sync, then PUT enabled per library. Adapted to the Seerr 3.5 API change). | **Skip** |
| App title and URL | "Home Services Requests", URL from `SEERR_EXTERNAL_URL` or `HOMEPAGE_HOST:5055`. | **Skip** |

## Accounts, credentials and secrets

| Feature | What it does | Matinee relevance |
|---|---|---|
| One shared login | `HOME_SERVICES_USERNAME/PASSWORD` (default admin/admin) applied to qBittorrent, RDTClient (admin/admin1, because of its password policy), Jellyfin, Sonarr, Radarr, Prowlarr (forms auth), Sportarr, the Jackett admin password and the janitor UI. | **Must** (replaced by Matinee accounts. One login for everything is the user-facing goal.) |
| Generated secrets | Passwords that aren't set are generated (`secrets.token_urlsafe(32)`) and stored 0600 under `/srv/media-stack`. | **Should** (Matinee's own secret store for provider keys) |
| Homepage widget secrets | Writes per-service API keys and qBittorrent creds to `/srv/media-stack/homepage-secrets` (0600), mounted read-only into Homepage. | **Skip** (Homepage tiles replaced) |
| Arr allowed-hosts | During updates: if a new Arr `allowedHosts` is empty, it fills it with hostname, FQDN, all interface addresses, Compose service names, DuckDNS domains and Homepage hosts (no wildcards). Existing lists are kept. | **Should** (Matinee: Host-header allowlist / CSRF origin check from known names) |
| KeePassXC sync | `sync-keepassxc.py` copies live URLs, logins and API keys into a KeePassXC "Home Services" group. | **Later** (export provider keys / account recovery) |
| No secrets in logs | Probes never echo URLs or bodies, Compose errors go to a private 0600 log, and Sportarr logging is lowered because it leaks keys. | **Must** |
| LAN-only trust model | admin/admin is acceptable only on the trusted LAN/VPN. Homepage has no login. | **Must** (Matinee: private-IP DuckDNS, home VPN for remote access, DESIGN §3) |

## Stremio importer (`stremio_importer.py`)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Source | Stremio desktop LocalStorage `localstorage.sqlite3` (Flatpak `~/.var/app/com.stremio.Stremio/data/stremio/storage`, read-only). Tries the newest database first. Merges the `library` and `library_recent` keys (UTF-16LE or str JSON). The newest `_mtime` wins per (type, id). | **Must** ✅ (first-run import of the Stremio library, DESIGN §14). Later: sync through the Stremio account API / add-on protocol instead. |
| Filters | Only `movie` and `series`. Skips entries that are `removed`, `temp`, or missing an id or name. | **Must** ✅ |
| ID-first matching | IMDb `tt…`, `tmdb:N`, or bare digits (TVDB for series, TMDB for movies) are tried before the title. A title match must be unique (normalized alphanumeric) and is only allowed for the title lookup term. Ambiguous items are logged as unresolved. | **Must** ✅ |
| Existing detection | Matched against existing entries by TVDB, TMDB or IMDb. Title is used only when either side lacks ids. | **Must** ✅ |
| Add policy | Quality profile `STREMIO_IMPORT_QUALITY_PROFILE` (Any), tag `STREMIO_IMPORT_TAG` (`stremio`), season folders. Series: monitor `future` (only episodes airing after the add date). Movies: **unmonitored** unless `STREMIO_IMPORT_MONITOR_MOVIES=true`. `minimumAvailability=released`. | **Must**. Map to Matinee modes: Stremio series = Follow (future only), Stremio movies = Stream (not Follow). |
| No backfill | `STREMIO_IMPORT_SEARCH_MISSING` (default false), so the import doesn't queue the whole back catalogue. | **Must** |
| Reconcile tagged items | On each run, `stremio`-tagged series get episodes monitored when aired ≥ the series' added date and unmonitored otherwise (undated episodes are left alone). Tagged movies are set to the movie-monitor policy. | **Should** |
| One-way, add-only | Never deletes Arr entries and never changes Stremio. | **Must** |
| Manual one-shot | Compose `manual` profile. `STREMIO_IMPORT_RUN_ONCE` true. Interval loop available (`STREMIO_IMPORT_INTERVAL_SECONDS`, minimum 300). | **Should** ("Import from Stremio" button) |
| Dry-run default | `STREMIO_IMPORT_DRY_RUN` true. `WOULD_ADD` / `WOULD_SET_MONITORED` logs. Summary counts: added / existing / would_add / unresolved / failed. | **Must** (import preview with a mapping summary) |

## PIA VPN container (`pia-vpn/entrypoint.sh`, `select-port.sh`): kept, Matinee watches it

| Feature | What it does | Matinee relevance |
|---|---|---|
| Region selection | `SERVER_REGIONS` (entrypoint default "Switzerland". `.env.example` uses "US California"). Matched against the PIA v6 server list region `name` **or** `id`. The first match is used. | **Must** (Matinee shows the region. A region switch needs the env changed and the container restarted, DESIGN §11.) |
| UDP port | Uses the PIA-advertised `groups.ovpnudp[0].ports[0]`, or the `OVPN_UDP_PORT` override. Validated 1–65535. | **Should** (display only) |
| Server failover | Tries each OpenVPN-UDP server in the region in order, waiting up to `CONNECT_TIMEOUT` (30 s) for `tun0` and the `0.0.0.0/1` gateway. | **Should** (display connected server/CN) |
| OpenVPN config | AES-256-GCM / AES-128-GCM / CHACHA20 / CBC fallbacks, auth sha256, `verify-x509-name` server CN, PIA CA 4096 bundle, `reneg-sec 0`. | **Skip** (kept as is) |
| Port forwarding | `PORT_FORWARDING=on` and the region's `port_forward=true`: gets a token, then `getSignature` on gateway port 19999, then decodes the payload (port, expires_at). Re-binds every `BIND_INTERVAL` (900 s). Renews the signature when within `SIGNATURE_REFRESH_BUFFER` (7 days) of expiry. Writes the port to `/srv/pia/forwarded_port` after a successful bind. | **Must** (Matinee reads `forwarded_port` and shows the port and its expiry) |
| Stale-port reset | Clears `forwarded_port` at the start of each session, so an old port is never treated as ready. | **Must** (Matinee: an empty file means "not ready", not an error) |
| LAN return routes | `LAN_NETWORK` (compose default `192.168.1.0/24,192.168.2.0/24`): `ip route replace <net> via <bridge gw> dev eth0`, so WebUI replies don't go out through the tunnel. | **Must** (Matinee on the LAN must reach qBittorrent at `pia-vpn:8080`. Health check for it.) |
| Reconnect loop | Any session end or failure restarts after `RETRY_INTERVAL` (30 s). curl uses 10 s connect / 45 s max so outages can't hang. | **Should** (Matinee shows reconnect events) |
| Namespace sharing | qbittorrent-vpn, prowlarr, qbittorrent-port-update, vpn-proxy, geckodriver and aa-browser all use `network_mode: service:pia-vpn`. Ports 8080/9696/8888/3001/4444 are published on pia-vpn. | **Must** (Matinee reaches qBittorrent and vpn-proxy through these published ports) |
| Kill switch | The entrypoint sets no firewall rules (no iptables). Whether traffic leaks through eth0's default route while OpenVPN is down was not verified; it is *unknown*. Consumers depend on pia-vpn with `restart: true`. The maintenance check only verifies that `1.1.1.1` routes via `tun0`. | **Must**. Matinee's kill-switch test (DESIGN §11). Treat as unverified today. |

## qBittorrent port updater (`update-port.sh`): kept

| Feature | What it does | Matinee relevance |
|---|---|---|
| Port sync | Polls `/pia/forwarded_port` (every 5 s while empty or 0, every 60 s after). On change it logs in to `localhost:8080` and sets `listen_port` through `app/setPreferences`. Retries after 10 s on login failure. | **Must** (keep the container. Matinee shows "qBittorrent listening on the forwarded port" (the maintenance check asserts `listen_port == forwarded_port`) and may re-apply it itself as a backstop.) |

## VPN forward proxy (`vpn-proxy`, tinyproxy :8888)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Egress through VPN | tinyproxy in the pia-vpn namespace. Allows 127.0.0.1, 192.168.0.0/16, 10.0.0.0/8 and 172.16.0.0/12. CONNECT only to 443/80. Timeout 600 s. Max 50 clients. Via name "duet-vpn-proxy". Used today by duet. | **Must** (Matinee sends all indexer and torrent-site traffic through it and fails closed, DESIGN §3) |

## Health probes and `--check` (`maintenance_probes.py`)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Runtime check | Every default-profile daemon is running, not restarting, not unhealthy, and on the pinned digest. qbittorrent-vpn, prowlarr and port-update are in the pia-vpn namespace. `ip route get 1.1.1.1` inside pia-vpn uses `tun0`. | **Must** ✅ (status page: VPN routing + namespace) |
| Arr probes | `system/status` version, `health` (excluding UpdateCheck) warnings with source/type/message, inventory count (series/movie/indexer), queue count, at least one enabled download client (list). | **Must** (Matinee internal health: indexers, clients, queue) |
| Optional integration refresh | `downloadclient/testall` and `indexer/testall` (400 is tolerated), then `CheckHealth`. Clears stale startup failures without grabbing anything. | **Must** (an indexer/client "Test all" button that never grabs) |
| qBittorrent probe | Login, torrent count, version, `listen_port == /srv/pia/forwarded_port`. | **Must** |
| RDTClient probe | Login with the RDTClient password, torrent count, qBit-compat version. | **Must** (debrid account check: auth, storage, expiry) |
| Jellyfin probe | Version, libraries, required plugins active, **real stream test**: one episode or movie must exist on disk and a `Videos/{id}/stream?Static=true` Range 0–1023 must return 200/206, a non-text content type and 1024 bytes. | **Must** (Matinee self-test: stream a byte range of a real library file) |
| Seerr probe | Status version and an admin API key check. | **Skip** |
| Jackett probe | Torznab `t=caps` contains `<caps`. | **Should** (indexer engine self-test) |
| Homepage / docker-proxy probes | HTTP GET with an allowed Host header; container count through the socket proxy. | **Skip** |
| Janitor probe | `/health` OK, no `last_error`, last success <3 h old (10800 s). It can require a pass newer than process start. | **Must** ("retention last ran OK" health item) |
| Sportarr probe | Version and league count. | **Must** (sports subsystem health) |
| DuckDNS probe | Each subdomain resolves (`<d>.duckdns.org:443`). | **Should** |
| Parallel and redacted | 6 workers. Errors report only "API request failed (HTTP n)" or the exception type. Credentials are never echoed. | **Must** |

## Update, backup and rollback (`update-containers.py` / `maintenance.py`)

| Feature | What it does | Matinee relevance |
|---|---|---|
| `--check` | Runtime + probes. Report saved to `~/.local/state/home-services-updates/last-check.json` (0600). | **Must** (status page; `matinee-cli check`) |
| `--apply` transaction | 1) Baseline check with integration refresh. 2) Tag each running image as `local/home-services-rollback:<run>-<svc>`. Write `rollback.compose.json` from the **live** container spec (env, mounts, entrypoint, cmd, init). 3) Copy compose, `.env`, the policy file and `.secrets`. 4) Pull track images and record repo digests. Rebuild local images (`--pull`) **before downtime**. 5) Re-check the baseline. 6) Stop services (90 s timeout). 7) Back up the `/srv/<root>` config dirs to tar, with a free-space check (2× size + 1 GiB) and a sha256 check. 8) Install Jellyfin plugins while it is stopped. 9) Start in dependency order (VPN first, waiting ≤180 s for `tun0`. Arr apps after prowlarr, qBittorrent and RDTClient). 10) Fix Arr hosts. 11) wait_check without the janitor (≤480 s, retried every 10 s). 12) Start the janitor and require a fresh janitor pass. 13) Write the digest lock `docker-compose.override.yaml` (0644, no creds). | **Should**. Matinee is one container; it needs its own versioned DB migrations with a pre-migration SQLite backup and a rollback image. The home-services updater still updates the Matinee, qBittorrent and pia-vpn containers. |
| Regression rules | Fails on: any probe not ok; any health **error** (even if it existed before); any **new** warning (old ones are recorded in the baseline); counts decreased; lost libraries, download clients or plugins; streaming regression; lost upstream connection. The fresh-janitor phase ignores count drops (cleanup may remove media). | **Should** (post-upgrade self-check in Matinee) |
| Automatic rollback | On failure after a verified backup: stop, verify the archive sha256, check every member is safe (no absolute paths, `..` or links), move the failed config dirs aside as `<root>.before-rollback-<run>`, extract, restore numeric owners, restore the previous override, start old images, check without the janitor, then with it. A backup failure just restarts the originals. | **Should** (Matinee DB restore on failed migration) |
| `--rollback <dir>` | Restores an older verified checkpoint on request. | **Should** |
| Never archives media | Only `/srv` config roots. Refuses a broad `/srv`. Media under `/mnt/stuff` is untouched. | **Must** (Matinee backups: DB + config, never media) |
| Single-instance lock | `flock` on the state dir lock. SIGTERM is treated as an interrupt and triggers rollback. | **Should** |
| Image channel policy | `container-update-policy.json` tracks (jellyfin 10.11.11, sportarr latest, seerr v3, homepage latest, docker-proxy latest, rdtclient latest). Others use the compose image. Manual and disabled profiles are never started. | **Later** (shrinks as Matinee replaces containers) |
| No re-setup | Initial account and setup jobs are not reapplied during updates. GUI settings stay authoritative. | **Must** (Matinee settings in its DB are never overwritten by defaults on upgrade) |
| On-demand only | No schedule is installed and the NixOS config is not changed. | **Should** |

## Homepage media tiles (`homepage/services.yaml`)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Watch group | Jellyfin (blocks + now playing), Seerr (request counts). | **Must** (Matinee home: now playing per user and pending requests) |
| Library Management group | Sonarr and Radarr (queue), Sportarr (custom API queue size), Prowlarr (indexer stats), Jackett (indexers). | **Must** (Matinee status page) |
| Downloads group | qBittorrent (leech progress and size), Premiumize/RDTClient (link). | **Must** (Matinee downloads page: speeds, progress, debrid) |
| Automation group | Media Janitor, Stremio Importer, PIA VPN container status. | **Must** ✅ (status page items) |
| Container status dots | Through the read-only docker-socket-proxy (`CONTAINERS=1, POST=0`). | **Should** (Matinee reads container state for qBittorrent, pia-vpn and vpn-proxy through the same proxy) |
| Media-volume free space | Shown on the dashboard. | **Must** ✅ |
| HTTPS names | tls-proxy (nginx) vhost per service, `<svc>.benwbooth-nixos.duckdns.org`, including `matinee.` → 8797 and a wildcard Let's Encrypt cert through DuckDNS DNS-01 (`screentime-cert`, renewed when <30 days left). | **Must** ✅ (already in place for Matinee) |

## Jellyfin Desktop Auto Crop (`jellyfin-desktop-autocrop/`)

| Feature | What it does | Matinee relevance |
|---|---|---|
| "Auto Crop Now" aspect action | Patched Jellyfin Desktop 2.0.0 (Flatpak, user install over Flathub). A manual action inserts the mpv lavfi `cropdetect=limit=16/255:round=2:reset=0`. After 350 ms it reads `lavfi.cropdetect.w/h/x/y` and sets `file-local-options/video-crop`. No transcoding and no screenshots. | **Must** (desktop libmpv player: Auto Crop button) |
| Safety thresholds | Rejects any crop that keeps less than half of either dimension. If there is no metadata yet, it retries up to 3 times, 250 ms apart. The filter is removed right after detection. There are no background rescans. | **Must** |
| Conservative black threshold | limit 16/255 keeps near-black picture detail in dark scenes. | **Must** |
| Reset behaviour | Choosing any normal aspect ratio removes the crop. The settings form snaps back to Normal so Auto Crop can be clicked again. | **Must** |
| Per-profile default | The installer sets the aspect to Normal in every profile, keeping a one-time `.pre-autocrop` backup. Uninstall restores the previous value. | **Skip** (installer-specific) |
| Web/Chromecast equivalent | None today. | **Later** (CSS `object-fit` crop from server-side cropdetect metadata for web/Cast) |

---

## Integration notes

1. **One queue-hygiene engine for all download sources.** Today the janitor patches over Arr queue states (dangerous, archive, sample, nothing importable, partial pack, grab mismatch, stalled, TBA), RDTClient quirks (finished action ignored, orphaned and provider-full entries) and path mapping. Matinee owns import, so these become first-class download states with one policy table: immediate / grace 15 min / stall 10 min / hold-for-TBA / never-while-mount-broken. Blocklist, one deduplicated replacement search and dry-run apply to every source (qBittorrent, Premiumize, future providers) **and to sports**, which today are not covered.
2. **One scoring engine.** The `Any` profile (resolution 4M/3M/2M/1M, cached or already-downloaded +100k, source 300/250/200/100/50, low-grade −5M, Blu-ray 2160p −100, executable −100M, min −10M, cutoff = cached WEB 2160p, 10 MB/min 4K floor) should be a plain Matinee profile. "Cached on <provider>" and "on disk" are native attributes. Release safety (title regex + file-list regex) is a hard reject in the same engine. Sonarr, Radarr, Sportarr and Seerr all used this one profile, so Matinee needs one default profile plus optional per-library overrides.
3. **One protection concept.** The `keep` tag (Sonarr series / Radarr movie / Sportarr league), the `stremio` tag, Seerr requests and Jellyfin favourites collapse into Matinee's per-title modes (Stream/Cache/Follow/Keep) plus a generic tag system. Retention, emergency cleanup and the planner read the same mode. Decide whether "watched" means the owner (today: the Jellyfin admin user only), everyone, or the follower, and make the preview page show which user blocks a deletion.
4. **One retention + disk-budget planner.** Normal retention (watched, ≥14 d file and torrent age, ratio ≥2 for real torrents only, history-linked, not streaming, category match, dependency-aware torrent removal, shared-path guard, unmonitor before delete, part-level for sports) and emergency (10% floor, TV and sports only, watched first, oldest watched first, re-measure after each delete, movies never) should share the planner that decides what to download, so nothing is queued that would break the floor.
5. **One debrid abstraction.** The cache proxy (hash resolution with SQLite cache, 40 s budget, 6 h / 15 min TTLs, batches of 50), the RDTClient settings (finished action = delete cloud copy, exclude regex) and the janitor's provider-copy cleanup (60 min after local completion, not in queue) are one native Premiumize client, with AllDebrid / Real-Debrid / TorBox behind the same trait. Provider priority Premiumize → AllDebrid → qBittorrent.
6. **One event bus instead of notifications between apps.** Arr→Jellyfin "refresh library" connections, Jellyfin Enhanced "trigger Seerr scan on item added", and the TBA refresh are internal events (import done, file deleted, metadata changed). User-facing notifications (Web Push, ntfy) are a separate single system.
7. **One health/status system.** Merge the maintenance probes (VPN `tun0` route, namespace membership, forwarded port == qBittorrent listen port, real byte-range stream test, indexer/client test-all without grabbing, retention-pass freshness <3 h, DuckDNS resolution, debrid account) with the Homepage tiles and the janitor dashboard into Matinee's status page. Keep the regression model: baseline warnings tolerated, new warnings and any errors flagged.
8. **One history/activity log.** Janitor actions (deleted / would delete), failed-import removals, recovery imports, provider-copy removals, Stremio import results and update reports go into one searchable history with reasons.
9. **One settings store.** About 40 env vars across the janitor, proxy, importer and bootstrap become DB-backed settings with explanations (beginner-friendly), validated with today's bounds. Updates must never overwrite user settings (today's "initial setup is not reapplied" rule).
10. **Fail-closed everywhere.** Matinee must keep these rules: missing data blocks deletion, a broken mount never triggers cleanup, a running import is never deleted underneath, a pack is deleted only when no file still depends on it, data on a shared path is kept, and secrets never appear in logs or error text.
11. **Things that exist only to bridge apps and can go:** Sportarr password hashing, Prowlarr schema reuse, the Seerr library-sync API change, Jellyfin plugin ABI pinning, Homepage secret files, the Jackett→Prowlarr mirror, the qBittorrent Jackett search plugin (replaced by Matinee's manual search page), and the Jellyfin queue-repair bug (keep only a generic library-consistency check).
12. **Kept and watched, not reimplemented:** pia-vpn (region, failover, port-forward bind/renew, LAN routes), update-port.sh and vpn-proxy. Matinee reads `/srv/pia/forwarded_port`, checks the qBittorrent `listen_port`, sends indexer traffic through :8888, and restarts pia-vpn through the docker proxy for reconnect or region change (the docker-proxy is `POST=0` today, so restart needs POST enabled or another path. This is unresolved).
