# qBittorrent WebUI (v5.x) and rdtclient: feature audit for Matinee

Sources checked (2026-11-28): qBittorrent `release-5.3.1` source (`src/webui/api/*controller.cpp`,
`src/webui/www/private/**`), `WebAPI_Changelog.md` at that tag (WebAPI up to 2.16.x),
wiki "WebUI API (qBittorrent 5.0)"; rdt-client `main` (README, `DbSettings.cs`, enums,
controllers, Angular templates). Endpoint and setting names below are copied from source.
Where a feature's version is unclear it says so.

Matinee context: qBittorrent's **backend stays** (in the `pia-vpn` netns) and Matinee replaces only
its frontend via the WebUI API; RSS in qBittorrent is off because Matinee does RSS (DESIGN §8).
rdtclient is replaced by native debrid clients in `matinee-debrid` (Premiumize in use, then
AllDebrid, Real-Debrid, TorBox). Sonarr/Radarr are replaced too, so rdtclient's "fake qBittorrent
for *arr" role becomes an internal call inside Matinee.

---

# qBittorrent WebUI

qBittorrent is a libtorrent-based BitTorrent client; its WebUI is a browser frontend (MooTools/JS)
served by the daemon (`qbittorrent-nox`) that talks to the WebUI API v2 (`/api/v2/<api>/<method>`,
cookie session `SID`, Basic auth since API 2.15.0, API key since 2.14.1). Since 5.0 "Pause/Resume"
are called "Stop/Start" (`torrents/stop`, `torrents/start`; old `pause`/`resume` removed). Matinee
needs to cover everything the household uses from the WebUI plus whatever it needs from the API for
torrent streaming and download management.

## Transfer list (main torrent table)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Torrent table with selectable columns | Columns: Status icon, Name, Size, Total Size, Progress, Status, Seeds, Peers, Down Speed, Up Speed, ETA, Ratio, Popularity, Category, Tags, Created On, Added On, Completed On, Tracker, Down Limit, Up Limit, Downloaded, Uploaded, Session Downloaded, Session Uploaded, Remaining, Time Active, Save path, Completed, Ratio Limit, Last Seen Complete, Last Activity, Availability, Incomplete Save Path, Reannounce In, Private | **Must** ✅ (core set: name, size, progress, status, seeds/peers, speeds, ETA, ratio, category, tags, added/completed, save path); rest **Should** behind a column picker. Merge with debrid jobs in one Downloads list |
| Column show/hide, reorder, resize, sort | Per-column context menu; sort by any column; persisted in browser | **Should** ✅ (desktop layout); mobile shows a fixed compact card |
| Text filter box | Filter by Name, Save Path, Info Hash v1, Info Hash v2; optional regex | **Must** ✅ (name), **Should** (path/hash/regex) |
| Multi-select, Select All, Invert Selection | Bulk actions on many torrents | **Must** |
| Double-click action | Configurable: open properties / start-stop / open folder / nothing (separate for completed and downloading) | **Later** |
| Live updates | `sync/maindata` incremental diffs (rid) at the configured refresh interval | **Must** ✅ (Matinee polls maindata server side and pushes over its own websocket to all clients) |
| Speed in title bar | Shows D/U speed in the browser tab title | **Later** (Hearth menu-bar widget covers this) |
| Top toolbar / status bar / filters sidebar toggles | View menu toggles | **Skip** (Matinee's own layout) |
| Queue column position (#) | Queue position when queueing enabled | **Should** ✅ |

## Torrent context menu / toolbar actions

| Feature | What it does | Matinee relevance |
|---|---|---|
| Start / Stop / Force Start | `torrents/start`, `torrents/stop`, `torrents/setForceStart` (force ignores queue limits) | **Must** ✅ |
| Start All / Stop All | Same with `hashes=all` | **Must** ✅ |
| Pause/Resume session | `transfer/pauseSession`, `transfer/resumeSession` (API 2.16.2, newest; `server_state.session_state`) | **Should** (a "pause all torrenting" switch; check the running version supports it, else fall back to stop all) |
| Remove (with/without files) | `torrents/delete` with `deleteFiles`; confirm dialog (setting `confirm_torrent_deletion`, default for "also delete files" `delete_torrent_content_files`) | **Must** ✅; deletions must go through Matinee's retention/janitor logic so imported hardlinks are not broken. Merge with janitor |
| Move to trash vs delete permanently | `torrent_content_remove_option` (Delete / MoveToTrash) | **Should** ✅ (expose as setting) |
| Set location (move storage) | `torrents/setLocation` moves data; `setSavePath`, `setDownloadPath` change paths without moving (newer API) | **Must** ✅ |
| Rename torrent | `torrents/rename` | **Should** ✅ |
| Rename files / folders | `torrents/renameFile`, `torrents/renameFolder`; WebUI has a bulk "Rename Files..." dialog with search/replace + regex | **Should** ✅ (single), **Later** (bulk regex renamer; Matinee import renames anyway) |
| Set comment | `torrents/setComment` (API 2.12.1) | **Later** |
| Category submenu | Set category / New... / Reset | **Must** ✅ |
| Tags submenu | Add/remove tags per torrent, `addTags`, `removeTags`, `setTags` (replace all) | **Must** ✅ (merge with Matinee's unified tag system) |
| Automatic Torrent Management toggle | `torrents/setAutoManagement`; ATM = save path follows category | **Should** ✅ |
| Limit download/upload rate | `torrents/setDownloadLimit` / `setUploadLimit` (bytes/s, per torrent) | **Should** ✅ |
| Limit share ratio | `torrents/setShareLimits` (ratioLimit, seedingTimeLimit, inactiveSeedingTimeLimit, `shareLimitsMode` Default/MatchAny/MatchAll, `shareLimitAction` Default/Stop/Remove/RemoveWithContent/EnableSuperSeeding; -2 global, -1 unlimited) | **Should** ✅; merge with janitor seeding rules (one retention engine decides) |
| Super seeding mode | `torrents/setSuperSeeding` | **Later** (rarely useful for this household) |
| Download in sequential order | `torrents/toggleSequentialDownload` (toggle, read state from `seq_dl`) | **Must** ✅ (torrent streaming) |
| Download first and last pieces first | `torrents/toggleFirstLastPiecePrio` (toggle, state `f_l_piece_prio`) | **Must** ✅ (torrent streaming: MP4 moov / MKV cues) |
| Force recheck | `torrents/recheck`; confirm setting `confirm_torrent_recheck` | **Must** ✅ |
| Force reannounce | `torrents/reannounce` (optional `trackers` subset, API 2.11.10) | **Must** ✅ |
| Queue: top / up / down / bottom | `topPrio`, `increasePrio`, `decreasePrio`, `bottomPrio` | **Should** ✅ (Matinee needs "top" for "play now" torrents) |
| Copy: name, info hash v1/v2, magnet link, torrent ID, comment, content path | Clipboard helpers | **Should** ✅ (magnet + hash + path) |
| Export .torrent | `torrents/export` | **Later** |
| Download a completed file from the browser | `torrents/downloadFile?hash&file` (API 2.16.0, newest; file index or relative path) | **Later** (Matinee serves files itself) |

## Filters sidebar

| Feature | What it does | Matinee relevance |
|---|---|---|
| Status filters with counts | All, Downloading, Seeding, Completed, Running, Stopped, Active, Inactive, Stalled, Stalled Uploading, Stalled Downloading, Checking, Moving, Errored (`torrents/info?filter=`) | **Must** ✅ (at least All/Downloading/Seeding/Completed/Stopped/Active/Stalled/Errored); counts shown |
| Categories tree with counts | All, Uncategorized, nested subcategories (`a/b`; subcategories always on since API 2.15.0); context menu: Add category, Add subcategory, Edit, Remove, Remove unused, Start/Stop/Remove torrents in category | **Must** ✅ (list + filter + CRUD) |
| Category properties | Save path, incomplete (download) path (use global / on with path / off); since API 2.16.2 per-category share limits (ratio, seeding time, inactive time, mode, action) | **Must** ✅ (save path), **Should** (download path, share limits; merge with janitor) |
| Tags list with counts | All, Untagged, each tag; Add tag, Remove tag, Remove unused tags; bulk start/stop/remove by tag | **Must** ✅ |
| Trackers list with counts | All, Trackerless, Tracker error, Other error, Warning, then one row per tracker host; context menu (remove tracker from all, etc.) | **Should** ✅ (error/warning filters useful for dead torrents; feed janitor stalled rules) |
| Collapse/expand, "hide zero/unused" options | Per-section collapsing; options to hide empty status/category entries | **Later** |

## Add torrent

| Feature | What it does | Matinee relevance |
|---|---|---|
| Add torrent file(s) | Upload one or more `.torrent` (`torrents/add` multipart `torrents`) | **Must** ✅ |
| Add torrent links | Magnet / http(s) URLs, one per line; option "open separate dialog for each torrent" | **Must** ✅ |
| Metadata preview before adding | `torrents/fetchMetadata` (URL/magnet), `parseMetadata` (file), `saveMetadata` (API 2.11.9): shows files tree, size, hashes, comment, date before committing | **Should** ✅ (lets Matinee reject archive/exe releases before adding, matches DESIGN safety rule) |
| Torrent Management Mode | Manual vs Automatic (`autoTMM`) | **Should** ✅ |
| Save path / incomplete path | `savepath`, `downloadPath`, `useDownloadPath` | **Must** ✅ (save path) |
| Rename on add | `rename` | **Later** |
| Category on add + "set as default category" | `category` | **Must** ✅ |
| Tags on add | `tags` | **Must** ✅ |
| Start torrent / add stopped | `stopped` (5.0 name; old `paused`) | **Must** ✅ |
| Stop condition | None / Metadata received / Files checked (`stopCondition`) | **Should** ✅ ("Metadata received" lets Matinee pick files before downloading) |
| Add to top of queue | `addToTopOfQueue` | **Should** ✅ (play-now streams) |
| Seed mode (skip hash check) | `seedMode` (API 2.16.0; replaced `skip_checking`) | **Later** |
| Sequential + first/last piece on add | `sequentialDownload`, `firstLastPiecePrio` | **Must** ✅ (streaming) |
| Content layout | Original / Create subfolder / Don't create subfolder (`contentLayout`) | **Should** ✅ |
| Per-torrent rate limits on add | `dlLimit`, `upLimit` | **Later** |
| Share limits on add | `ratioLimit`, `seedingTimeLimit`, `inactiveSeedingTimeLimit`, share limit action | **Should** ✅ (set from janitor policy) |
| File selection + priorities on add | Files tab with filter box; priorities Do not download / Normal / High / Maximum; "Save as .torrent file" button (file priorities on add since API 2.11.9) | **Must** ✅ (streaming one episode from a season pack) |
| Download via search plugin | `downloader` param (API 2.13.1) | **Skip** (search plugins replaced) |
| Duplicate handling | When adding an existing torrent: merge trackers (`merge_trackers`) or ignore; optional confirmation | **Should** ✅ (Matinee should detect duplicates by hash across qBit and debrid) |
| Response counts | `success_count`, `pending_count`, `failure_count`, `added_torrent_ids` (API 2.14.0; 202 when pending, 409 when all fail) | **Must** (use ids to track the add; older versions return "Ok."/"Fails.") |
| Register as magnet handler | Browser `registerProtocolHandler` for magnet: | **Should** ✅ (Matinee web UI as magnet handler; merge with rdtclient's same feature) |

## Per-torrent properties panel

| Feature | What it does | Matinee relevance |
|---|---|---|
| General tab: Transfer | Progress bar (+ piece bar), Availability, Time Active (+ seeding time), ETA, Connections (limit), Downloaded/Uploaded (session), Seeds, Peers, Download/Upload speed (avg), D/U limit, Wasted, Share Ratio, Reannounce In, Last Seen Complete, Popularity | **Must** ✅ (core subset), **Should** (rest) |
| General tab: Information | Total Size, Pieces (count x size, have), Created By, Added On, Completed On, Created On, Private, Info Hash v1, Info Hash v2, Save Path, Comment (`torrents/properties`) | **Should** ✅ |
| Distributed copies (availability) | `availability` in properties (API 2.15.1) | **Should** ✅ |
| Trackers tab | List: URL/announce endpoint, Tier, Status, Peers, Seeds, Leeches, Times Downloaded, Message; DHT/PeX/LSD pseudo-rows; endpoint sub-rows per address (API 2.13.0: `endpoints`, `next_announce`, `min_announce`, status 5 error / 6 unreachable) | **Should** ✅ |
| Tracker actions | Add trackers (`addTrackers`, `hash=all` for every torrent), Edit URL / tier (`editTracker`), Remove (`removeTrackers`), Copy URL, Force reannounce to all | **Should** ✅ (add public trackers to slow torrents) |
| Peers tab | Country flag, IP/Address, Port, Connection type, Flags, Client, Peer ID client, Progress, Down/Up speed, Downloaded, Uploaded, Relevance, Contribution (API 2.16.0), Files; live via `sync/torrentPeers`; host names optional | **Should** ✅ |
| Peer actions | Add peers (`torrents/addPeers`), Copy IP:port, Ban peer permanently (`transfer/banPeers`) | **Later** |
| HTTP Sources (web seeds) tab | List URLs; Add / Edit / Remove / Copy (`webseeds`, `addWebSeeds`, `editWebSeed`, `removeWebSeeds`; add/edit/remove are newer API, exact version not checked) | **Later** |
| Content tab | File tree: Name, Total Size, Progress, Download Priority, Remaining, Availability; filter; rename; priority Do not download / Normal / High / Maximum (`torrents/files`, `torrents/filePrio`, values 0/1/6/7); "Toggle selection" | **Must** ✅ (file priorities are how streaming skips other files) |
| Piece map | Graphical bar of downloaded/downloading/missing pieces from `torrents/pieceStates` (0 missing, 1 downloading, 2 have) | **Must** ✅ (Matinee's seek bar shows downloaded ranges; DESIGN §5) |
| Piece hashes | `torrents/pieceHashes` (SHA-1 per piece, v1) | **Later** (could verify partial data while streaming; not needed) |
| Piece availability | `torrents/pieceAvailability` (API 2.15.1): swarm copies per piece | **Should** (predict whether a seek target will arrive soon; warn "no seeds have this part") |
| Per-piece priority | Not in the WebUI API; only file priority, sequential, first/last-piece toggles exist | **Note**: confirmed absent, matches DESIGN §5 limitation |
| Torrent SSL parameters | `torrents/SSLParameters` / `setSSLParameters` (SSL torrents) | **Skip** (niche, not used) |

## Speed limits and scheduler

| Feature | What it does | Matinee relevance |
|---|---|---|
| Global download/upload limits | `transfer/setDownloadLimit`, `setUploadLimit`, or `getSpeedLimits`/`setSpeedLimits` (API 2.16.0, all four at once); prefs `dl_limit`, `up_limit` | **Must** ✅ |
| Alternative speed limits | `alt_dl_limit`, `alt_up_limit`; toggle via `transfer/toggleSpeedLimitsMode`, set via `setSpeedLimitsMode` (newer), read `speedLimitsMode` | **Must** ✅ (download windows, DESIGN §2) |
| Alternative speed scheduler | `scheduler_enabled`, `schedule_from_hour/min`, `schedule_to_hour/min`, `scheduler_days` (every day / weekdays / weekends / single day) | **Must** ✅ (qBit's own scheduler drives Matinee's download windows; one window only, Matinee may need to drive multiple windows itself) |
| Rate-limit settings | `limit_utp_rate`, `limit_tcp_overhead`, `limit_lan_peers` | **Should** ✅ (LAN peers off by default matters for Chromecast/local) |
| Status bar speed click | Click speed in status bar to set global limits quickly; alt-speed toggle icon | **Must** ✅ (merge with Hearth widget quick toggle) |

## Status bar

| Feature | What it does | Matinee relevance |
|---|---|---|
| Connection status | Connected / Firewalled / Disconnected (`server_state.connection_status`) | **Must** ✅ (merge with VPN/port-forward status page) |
| DHT nodes count | `dht_nodes` | **Should** ✅ |
| Free disk space | `free_space_on_disk`; `app/getFreeSpaceAtPath` (API 2.15.2) | **Must** ✅ (merge with janitor free-space floor) |
| External IP | `status_bar_external_ip` (shows last external IPv4/IPv6) | **Must** ✅ (proves traffic exits PIA; merge with kill-switch check) |
| Global D/U speed + session totals | `dl_info_speed`, `up_info_speed`, `dl_info_data`, `up_info_data` | **Must** ✅ |
| Alternative speed indicator | Icon toggles alt mode | **Must** ✅ |

## Statistics window

| Feature | What it does | Matinee relevance |
|---|---|---|
| User statistics | All-time upload/download, all-time share ratio, session waste, connected peers | **Should** ✅ |
| Cache / performance statistics | Read cache hits, total buffer size, write/read cache overload, queued I/O jobs, average time in queue, total queued size, request latency (2.16.0) | **Later** |
| Tracker statistics | Queued tracker announces (API 2.16.0) | **Later** |

## Execution log

| Feature | What it does | Matinee relevance |
|---|---|---|
| General log | `log/main` with filters Normal / Info / Warning / Critical and `last_known_id`; searchable table (Message, Timestamp, Log Type) | **Should** ✅ (merge into Matinee's unified log viewer, tagged source=qbittorrent) |
| Blocked IPs (peer log) | `log/peers`: IP, Timestamp, Status (blocked/banned), Reason | **Later** |
| File logging options | `file_log_enabled`, path, backup, max size, delete old after N days/months/years | **Skip** (backend config, leave as is) |

## Search engine (plugins)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Search tabs | `search/start` (pattern, category, plugins), `status`, `results` (paginated), `stop`, `delete`; result filters (seeds range, size range, names only vs everywhere); open description page; download | **Skip** (Matinee indexers replace plugins; merge with Prowlarr/Jackett audit) |
| Plugin management | `search/plugins`, `installPlugin` (URL or file), `uninstallPlugin`, `enablePlugin`, `updatePlugins`; needs Python | **Skip** (Cardigann engine replaces) |
| Store search jobs/results | `store_search_jobs`, `store_search_job_results` (API 2.16.1) | **Skip** |

## RSS reader and auto-downloader

| Feature | What it does | Matinee relevance |
|---|---|---|
| Feeds and folders | `rss/addFolder`, `addFeed`, `setFeedURL`, `setFeedRefreshInterval`, `removeItem`, `moveItem`, `items` (withData), `markAsRead`, `refreshItem`; unread counts; open article/news URL; download article torrent | **Skip** in qBit (Matinee owns RSS sync, DESIGN §8); merge with Sonarr/Radarr RSS sync |
| Auto-download rules | `rss/setRule`, `renameRule`, `cloneRule` (2.15.4), `removeRule`, `rules`, `matchingArticles`, `exportRules`/`importRules` (2.16.2); rule fields: enabled, must contain, must not contain, use regex, episode filter (e.g. `1x2;8-15;5;30-;`), smart episode filter, ignore days, last match, affected feeds, assign category, add tags, save path, add stopped (global/always/never), content layout, previously matched episodes (clear) | **Skip** as a qBit feature; **Should** ✅ borrow semantics (must/must-not, episode filter, smart filter for repacks/propers) for Matinee's own RSS rules, e.g. for non-catalog feeds |
| RSS settings | `rss_refresh_interval`, `rss_fetch_delay`, `rss_max_articles_per_feed`, `rss_processing_enabled`, `rss_auto_downloading_enabled`, `rss_download_repack_proper_episodes`, `rss_smart_episode_filters` | **Skip** (keep off; Matinee should assert they are off at startup) |

## Tools: torrent creator, cookies, client data

| Feature | What it does | Matinee relevance |
|---|---|---|
| Torrent creator | `torrentcreator/addTask` (source path, format v1/v2/hybrid, piece size, private, start seeding, trackers, web seeds, comment, source, ignore dotfiles), `status`, `torrentFile`, `deleteTask` | **Skip** (household does not create torrents) |
| Manage cookies | `app/cookies`, `app/setCookies` (API 2.11.3) for private-tracker/RSS downloads | **Skip** (Matinee fetches .torrent files itself through its indexers) |
| Client data store | `clientdata/load`, `clientdata/store` (API 2.13.1): WebUI-side shared settings | **Skip** (Matinee has its own DB) |
| Directory browser | `app/getDirectoryContent` (optional metadata) for path pickers | **Should** ✅ (path pickers in move/save dialogs; Matinee can browse its own FS, but qBit's view of paths may differ in the netns/container) |

## Options > Behavior

| Feature | What it does | Matinee relevance |
|---|---|---|
| Language (`locale`) | WebUI language | **Skip** (English household) |
| Transfer list options | Alternating row colors, confirm torrent deletion, double-click action, hide zero/unused filters | **Later** |
| Status bar external IP (`status_bar_external_ip`) | Show external IP | **Must** ✅ (see status bar) |
| Performance warning (`performance_warning`) | Log libtorrent performance alerts | **Later** |
| Search job persistence | `store_search_jobs`, `store_search_job_results` | **Skip** |
| Custom WebUI settings | Color scheme, etc. (client side) | **Skip** |
| File log settings | See Execution log | **Skip** |
| Confirm remove all tags / remove tracker from all | `confirm_remove_all_tags`, `confirm_remove_tracker_from_all_torrents` (2.16.2) | **Later** (Matinee does its own confirms) |

## Options > Downloads

| Feature | What it does | Matinee relevance |
|---|---|---|
| When adding a torrent | `torrent_content_layout`, `add_to_top_of_queue`, `add_stopped_enabled`, `torrent_stop_condition`, `merge_trackers` (duplicates), `auto_delete_mode` (delete .torrent files afterwards; values not documented in wiki) | **Should** ✅ (Matinee sets these per add anyway; show defaults) |
| Pre-allocate disk space | `preallocate_all` | **Later** (bad for streaming if on; Matinee may warn) |
| Append .!qB to incomplete files | `incomplete_files_ext` | **Should** ✅ (must be understood by Matinee's file serving: streaming reads the `.!qB` path while incomplete) |
| Keep unselected files in ".unwanted" folder | `use_unwanted_folder` | **Should** ✅ (affects paths Matinee reads; note for importer) |
| Saving management (ATM defaults) | `auto_tmm_enabled`, relocate on category change (`torrent_changed_tmm_enabled`), on default path change (`save_path_changed_tmm_enabled`), on category path change (`category_changed_tmm_enabled`), `use_category_paths_in_manual_mode` | **Should** ✅ |
| Default save path / incomplete path | `save_path`, `temp_path_enabled`, `temp_path`; `app/defaultSavePath` | **Must** ✅ |
| .torrent backups | `torrent_files_backup_enabled`/`dir`, finished backup dir, `remove_torrent_file_backup` (2.16.0; replaced `export_dir`, `export_dir_fin`) | **Later** |
| Watched folders | `scan_dirs` (folder -> save location rule) | **Later** (merge with rdtclient watch folder into one Matinee watch-folder feature) |
| Excluded file names | `excluded_file_names_enabled`, `excluded_file_names` (glob list; files set to do-not-download) | **Should** ✅ (merge with rdtclient include/exclude regex + DESIGN reject-exe rule: one file-filter engine) |
| Email notification on completion | `mail_notification_*` (sender, to, SMTP server, encryption type None/SSL/STARTTLS, auth, user, password); `app/sendTestEmail` | **Skip** in qBit (merge into Matinee's unified notification system) |
| Run external program on added | `autorun_on_torrent_added_enabled/program` (placeholders %N %L %G %F %R %D %C %Z %T %I %J %K) | **Skip** (Matinee polls maindata; no hook needed) |
| Run external program on finished | `autorun_enabled`, `autorun_program` | **Skip** (same; optional **Later** webhook to Matinee for faster import) |

## Options > Connection

| Feature | What it does | Matinee relevance |
|---|---|---|
| Peer connection protocol | `bittorrent_protocol` (TCP+uTP / TCP / uTP) | **Later** |
| Listening port, random port, UPnP/NAT-PMP | `listen_port`, `random_port`, `upnp` | **Must** ✅ (listening port must equal the PIA forwarded port; Matinee shows mismatch and can set `listen_port` after PIA rotates the port. UPnP should be off inside VPN) |
| SSL listen port | `ssl_enabled`, `ssl_listen_port` (SSL torrents) | **Skip** |
| Connection limits | `max_connec`, `max_connec_per_torrent`, `max_uploads`, `max_uploads_per_torrent` | **Should** ✅ |
| I2P (experimental) | `i2p_enabled`, address, port, mixed mode, PEX, tunnel quantities/lengths/variance | **Skip** (not used) |
| Proxy server | `proxy_type` (None/SOCKS4/SOCKS5/HTTP), ip, port, auth, hostname lookup via proxy, use for BitTorrent / peer connections / RSS / misc | **Should** ✅ (read-only check that qBit is not misrouted; VPN netns does the real work) |
| IP filtering | `ip_filter_enabled`, `ip_filter_path` (.dat/.p2p), apply to trackers; manually banned IPs list (`banned_IPs`) | **Later** |
| Network interface binding | `current_network_interface`, `current_interface_address`; `app/networkInterfaceList`, `networkInterfaceAddressList` | **Must** ✅ (bind to the VPN interface, e.g. `tun0`/`wg0`, as a second kill switch; Matinee's VPN page should show and verify it) |

## Options > Speed

| Feature | What it does | Matinee relevance |
|---|---|---|
| Global and alternative limits | `dl_limit`, `up_limit`, `alt_dl_limit`, `alt_up_limit` | **Must** ✅ |
| Scheduler | `scheduler_*` (see above) | **Must** ✅ |
| Apply limits to uTP / overhead / LAN | `limit_utp_rate`, `limit_tcp_overhead`, `limit_lan_peers` | **Should** ✅ |

## Options > BitTorrent

| Feature | What it does | Matinee relevance |
|---|---|---|
| Privacy | `dht`, `pex`, `lsd`, `encryption` (prefer/require/disable), `anonymous_mode` | **Should** ✅ (show; DHT needed for magnet-only adds) |
| Max active checking torrents | `max_active_checking_torrents` | **Later** |
| Torrent queueing | `queueing_enabled`, `max_active_downloads`, `max_active_uploads`, `max_active_torrents`, `dont_count_slow_torrents`, slow dl/ul thresholds, `slow_torrent_inactive_timer` | **Must** ✅ (streams must bypass the queue: force start or top of queue; Matinee needs to know queue state) |
| Seeding limits (global) | `max_ratio_enabled`/`max_ratio`, `max_seeding_time_enabled`/`max_seeding_time`, `max_inactive_seeding_time_enabled`/`max_inactive_seeding_time`, `share_limits_mode` (2.15.3), `max_ratio_act` (Stop / Remove / Remove with content / Enable super seeding) | **Must** ✅ (merge with janitor min-ratio/age rules: one seeding policy; qBit's action must never delete content Matinee still needs) |
| Automatically add trackers | `add_trackers_enabled`, `add_trackers`; fetched list from URL `add_trackers_from_url_enabled`, `add_trackers_url` (+ fetched list shown) | **Should** ✅ (merge with rdtclient tracker enrichment list) |
| Announce settings | `announce_to_all_trackers`, `announce_to_all_tiers`, `announce_ip`, `announce_port`, `reannounce_when_address_changed` (Advanced) | **Later** (reannounce-on-address-change matters when VPN reconnects: **Should** ✅) |

## Options > RSS

See RSS section: all **Skip** (Matinee owns RSS); Matinee should keep `rss_processing_enabled` and `rss_auto_downloading_enabled` false.

## Options > WebUI

| Feature | What it does | Matinee relevance |
|---|---|---|
| Listen address / port / UPnP | `web_ui_address`, `web_ui_port`, `web_ui_upnp` | **Skip** (fixed by deployment; Matinee stores the URL) |
| HTTPS | `use_https`, cert and key paths | **Skip** |
| Username / password | `web_ui_username`, password (write-only) | **Must** ✅ (Matinee stores credentials; no other user logs into qBit) |
| API key | `web_ui_api_key`, `app/rotateAPIKey` (2.14.1), `app/deleteAPIKey` | **Should** ✅ (prefer API key over cookie login when available) |
| Bypass auth for localhost / whitelisted subnets | `bypass_local_auth`, `bypass_auth_subnet_whitelist_enabled/whitelist` | **Should** ✅ (Matinee in same netns could skip auth; prefer API key) |
| Brute-force ban | `web_ui_max_auth_fail_count`, `web_ui_ban_duration` | **Should** ✅ (Matinee must not get its own IP banned with a bad password: back off on 401/403) |
| Session timeout / session count limit | `web_ui_session_timeout`, `web_ui_sessions_count_limit` (2.16.0) | **Should** ✅ (re-login on 403) |
| Alternative WebUI | `alternative_webui_enabled/path` | **Skip** |
| Security | Clickjacking protection, CSRF protection, secure cookie, host header validation, server domains `web_ui_domain_list` | **Should** ✅ (CSRF requires correct `Referer`/`Origin`; host header validation requires Matinee to use an allowed host) |
| Custom HTTP headers | `web_ui_use_custom_http_headers_enabled`, `web_ui_custom_http_headers` | **Skip** |
| Reverse proxy support | `web_ui_reverse_proxy_enabled`, `web_ui_reverse_proxies_list` | **Skip** |
| Dynamic DNS | `dyndns_enabled`, service (DynDNS / No-IP), user, password, domain | **Skip** (not used) |

## Options > Advanced (qBittorrent section)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Resume data storage | `resume_data_storage_type` (fastresume files / SQLite) | **Skip** |
| Torrent content removing mode | `torrent_content_remove_option` (delete / move to trash) | **Should** ✅ |
| Physical memory limit | `memory_working_set_limit` (MiB) | **Later** |
| Network interface / optional IP to bind | `current_network_interface`, `current_interface_address` | **Must** ✅ (VPN binding, see Connection) |
| Save resume data / statistics interval | `save_resume_data_interval`, `save_statistics_interval` | **Skip** |
| .torrent file size limit | `torrent_file_size_limit` | **Skip** |
| Confirm recheck | `confirm_torrent_recheck` | **Skip** (Matinee confirms itself) |
| Recheck completed torrents | `recheck_completed_torrents` | **Later** |
| Instance name | `app_instance_name` (shown in title) | **Skip** |
| Refresh interval | `refresh_interval` (WebUI polling, ms) | **Skip** (Matinee's own poll rate) |
| Resolve peer countries / host names | `resolve_peer_countries`, `resolve_peer_host_names` | **Later** |
| Reannounce when IP/port changes | `reannounce_when_address_changed` | **Should** ✅ (VPN reconnects) |
| Embedded tracker | `enable_embedded_tracker`, port, port forwarding | **Skip** |
| Mark-of-the-Web | `mark_of_the_web` (Windows/macOS) | **Skip** |
| Ignore SSL errors | `ignore_ssl_errors` | **Skip** |
| Python executable path | `python_executable_path` (search plugins) | **Skip** |
| Start session paused / shutdown timeout | `start_paused`, `shutdown_timeout` | **Later** |
| Bdecode limits | `bdecode_depth_limit`, `bdecode_token_limit` | **Skip** |

## Options > Advanced (libtorrent section)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Disk I/O | `async_io_threads`, `hashing_threads`, `file_pool_size`, `checking_memory_use`, `disk_cache`, `disk_cache_ttl`, `disk_queue_size`, `disk_io_type` (default / mmap / posix), `disk_io_read_mode`, `disk_io_write_mode`, `enable_coalesce_read_write`, `enable_piece_extent_affinity`, `enable_upload_suggestions` | **Later** (raw key/value editor for the owner; `disk_io_write_mode` affects how soon written pieces are readable for streaming: worth one test) |
| Send buffers / sockets | `send_buffer_watermark`, low watermark, factor, `socket_send_buffer_size`, `socket_receive_buffer_size`, `socket_backlog_size`, `connection_speed`, `seeding_outgoing_connections` | **Later** |
| Outgoing ports / UPnP lease / ToS | `outgoing_ports_min/max`, `upnp_lease_duration`, `peer_tos` | **Later** |
| uTP-TCP mixed mode, IDN, multi connections | `utp_tcp_mixed_mode`, `idn_support_enabled`, `enable_multi_connections_from_same_ip`, `..._same_peer_id`, `hostname_cache_ttl` | **Later** |
| Tracker/HTTPS safety | `validate_https_tracker_certificate`, `ssrf_mitigation`, `block_peers_on_privileged_ports` | **Later** |
| Choking | `upload_slots_behavior`, `upload_choking_algorithm` | **Later** |
| Announces | `announce_to_all_trackers`, `announce_to_all_tiers`, `announce_ip`, `announce_port`, `max_concurrent_http_announces`, `stop_tracker_timeout` | **Later** |
| Peer turnover | `peer_turnover`, `peer_turnover_cutoff`, `peer_turnover_interval` | **Later** |
| Request queue | `request_queue_size`, `max_outstanding_block_requests` (2.16.0) | **Later** (may help streaming throughput) |
| DHT bootstrap nodes | `dht_bootstrap_nodes` | **Later** |
| WebTorrent STUN server | `webtorrent_stun_server` (2.16.1; WebTorrent support is new, details unverified) | **Later** (WebTorrent peers could matter for streaming; unverified) |

## Application / meta

| Feature | What it does | Matinee relevance |
|---|---|---|
| Version info | `app/version`, `app/webapiVersion`, `app/buildInfo` (qt, libtorrent, boost, openssl, zlib, bitness, platform), `app/processInfo` (launch time, 2.15.1) | **Must** ✅ (Matinee gates features on `webapiVersion`, e.g. pauseSession, setSpeedLimits, pieceAvailability; shows on status page) |
| Shutdown | `app/shutdown` | **Skip** (container managed) |
| Preferences get/set | `app/preferences`, `app/setPreferences` (`json=` partial object) | **Must** ✅ |
| Auth | `auth/login` (401 on bad creds since 2.14.0), `auth/logout`, Basic auth (2.15.0), API key | **Must** ✅ |

## API v2 endpoint list (qBittorrent 5.3.1)

All exist in source at `release-5.3.1`; newest ones are version gated (see notes above).

- **auth**: login, logout
- **app**: version, webapiVersion, buildInfo, processInfo, shutdown, preferences, setPreferences, defaultSavePath, sendTestEmail, getDirectoryContent, getFreeSpaceAtPath, cookies, setCookies, rotateAPIKey, deleteAPIKey, networkInterfaceList, networkInterfaceAddressList
- **log**: main, peers
- **sync**: maindata (incremental: `rid`, `full_update`, `torrents`, `torrents_removed`, `categories`, `categories_removed`, `tags`, `tags_removed`, `trackers`, `server_state`), torrentPeers
- **transfer**: info, uploadLimit, downloadLimit, setUploadLimit, setDownloadLimit, getSpeedLimits, setSpeedLimits, toggleSpeedLimitsMode, speedLimitsMode, setSpeedLimitsMode, banPeers, pauseSession, resumeSession
- **torrents**: count, info (filter, category, tag, sort, reverse, limit, offset, hashes, private, includeTrackers, includeFiles), properties, trackers, webseeds, addWebSeeds, editWebSeed, removeWebSeeds, files, pieceHashes, pieceStates, pieceAvailability, add, addTrackers, editTracker, removeTrackers, addPeers, stop, start, filePrio, uploadLimit, downloadLimit, setUploadLimit, setDownloadLimit, setShareLimits, toggleSequentialDownload, toggleFirstLastPiecePrio, setSuperSeeding, setForceStart, delete, increasePrio, decreasePrio, topPrio, bottomPrio, setLocation, setSavePath, setDownloadPath, rename, setComment, setAutoManagement, recheck, reannounce, setCategory, createCategory, editCategory, removeCategories, categories, addTags, setTags, removeTags, createTags, deleteTags, tags, renameFile, renameFolder, export, SSLParameters, setSSLParameters, fetchMetadata, parseMetadata, saveMetadata, downloadFile
- **rss**: addFolder, addFeed, setFeedURL, setFeedRefreshInterval, removeItem, moveItem, items, markAsRead, refreshItem, setRule, exportRules, importRules, renameRule, cloneRule, removeRule, rules, matchingArticles
- **search**: start, stop, status, results, delete, downloadTorrent, plugins, installPlugin, uninstallPlugin, enablePlugin, updatePlugins
- **torrentcreator**: addTask, status, torrentFile, deleteTask
- **clientdata**: load, store

Matinee's `matinee-qbit` minimum set: auth/*, app/version+webapiVersion+preferences+setPreferences+defaultSavePath+getFreeSpaceAtPath+networkInterface*, sync/maindata+torrentPeers, transfer/*, torrents/{info,properties,trackers,files,pieceStates,pieceAvailability,add,fetchMetadata,start,stop,delete,recheck,reannounce,filePrio,toggleSequentialDownload,toggleFirstLastPiecePrio,setForceStart,topPrio,setLocation,setCategory,categories,createCategory,editCategory,removeCategories,tags,addTags,removeTags,createTags,deleteTags,setShareLimits,setUploadLimit,setDownloadLimit,addTrackers,rename}, log/main. Note the toggle endpoints are toggles, not setters: read state from maindata before calling.

---

# rdtclient (rogerfar/rdt-client)

rdtclient is a .NET + Angular web app that sends torrents (and NZBs for some providers) to a debrid
service, waits for the provider to finish them, downloads the resulting files to the local disk
(or symlinks them from an rclone mount), optionally unpacks archives, then cleans up. It emulates the
qBittorrent WebUI API (and part of SABnzbd's) so Sonarr/Radarr treat it as a download client.
Live UI updates via SignalR. Single login user. Default port 6500.

## Debrid providers

| Feature | What it does | Matinee relevance |
|---|---|---|
| Premiumize | Torrents and NZB (transfers API); premium account | **Must** ✅ (in use; primary) |
| AllDebrid | Torrents (magnets) | **Later** (AllDebrid is switched off in home-services; only Premiumize is used. Was Must.) (second in provider order) |
| Real-Debrid | Torrents; optional custom "API Hostname" setting (RD only); file selection step (`WaitingForFileSelection` status) | **Should** (note: RD removed its instant-availability endpoint in late 2024, so "cached" must be inferred by adding and checking; behaviour of AllDebrid's cache check also changed around then, unverified) |
| TorBox | Torrents and NZB; "Prefer zipped downloads" option (download whole torrent as .zip and unpack) | **Should** |
| DebridLink | Torrents | **Later** (not in DESIGN list; only if cheap via a shared trait) |
| HIGHWAY (high-way.me) | Torrents + Usenet; WebDAV mount mode or signed per-file URLs, ZIP fallback | **Skip** (not used) |
| One active provider at a time | rdtclient uses a single configured provider | **Note**: Matinee improves on this with an ordered fallback list (Premiumize -> AllDebrid -> qBittorrent) |
| API key per provider | `ApiKey` setting | **Must** (secrets stored encrypted / outside DB dumps) |
| Account / premium status | Navbar shows premium status and expiry ("Premium Status", "Not premium") from the provider user endpoint | **Must** ✅ (status page: expiry date, warn N days before; Premiumize also has fair-use points: **Should** show them) |
| Rate-limit status | Banner "Debrid provider rate limit reached" (`RateLimitStatus` endpoint) | **Must** ✅ (back off and show it) |
| Provider connection timeout | `Provider.Timeout` (s, default 10) | **Should** |
| Provider check interval | `CheckInterval` (s, min 3, default 10; x3 when idle) | **Should** |
| Max parallel provider transfers | `MaxParallelDownloads` (queue on our side before sending to provider; 0 = all at once) | **Should** (Premiumize/AllDebrid have active-transfer caps) |
| Auto import from provider | `AutoImport`: pick up transfers added directly on the provider website, with their own default settings | **Later** (nice: something added on Premiumize's site shows up in Matinee) |
| Auto delete when removed from provider | `AutoDelete`: cancel local download if the cloud copy disappears | **Should** |
| Check availability before adding | `CheckFiles` / `CheckFilesMagnet` endpoints return the provider's file list for a torrent/magnet | **Must** ✅ (instant-availability check; merges with `debrid-cache-proxy` replacement and release decision engine) |

## Adding torrents (web UI)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Add magnet link | `UploadMagnet` | **Must** ✅ |
| Add .torrent file(s) | `UploadFile`, multiple files | **Must** |
| Add NZB file / NZB link | `UploadNzbFile`, `UploadNzbLink` (TorBox, Premiumize, HIGHWAY only) | **Later** (Usenet low priority; Premiumize supports it so it is cheap later) |
| Download action on add | Download all files / download all available files / manually select files (`TorrentDownloadAction`) | **Must** (manual select = pick one episode from a pack) |
| Post-torrent (host) download action | "Download all files to host" vs "Don't download any files to host" (keep in cloud only) | **Must** ✅ (= Matinee's Stream mode vs Cache/Keep: cloud-only for streaming) |
| Category on add | Category becomes a subfolder of download path | **Must** ✅ (merge with qBit categories into one category model) |
| Priority | 1 = highest, 0 = disabled (download order) | **Should** (play-now items first) |
| Downloader per torrent | Bezzad / Aria2c / Symlink / Synology chosen per torrent | **Skip** per torrent (Matinee has one internal downloader) |
| Advanced settings on add | All per-torrent defaults below can be overridden in the dialog | **Should** |
| Copy added torrent files | `CopyAddedTorrents` dir: keep a copy of every .torrent/magnet | **Later** |
| Register as magnet link handler | Settings button registers browser handler | **Should** (merge with qBit magnet handler: one Matinee handler that routes to debrid or torrent) |
| Watch folder | `Watch.Path`, error path, processed path, interval (min 10 s), own import defaults | **Later** (merge with qBit `scan_dirs` into one watch-folder feature) |

## Per-torrent defaults (GUI, qBittorrent/*arr, Watch, Auto-import each have their own set)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Only download available files | `OnlyDownloadAvailableFiles`: skip files the provider did not fetch | **Must** |
| Minimum file size | `MinFileSize` (MB): skip samples/nfo | **Must** ✅ (merge into one file-filter engine with qBit excluded names) |
| Include regex / Exclude regex | `IncludeRegex` / `ExcludeRegex` (one or the other); `VerifyRegex` endpoint tests a regex against a torrent's files | **Must** (same unified filter; preview which files match) |
| Automatic retry download | `DownloadRetryAttempts` (default 3) per file | **Must** ✅ |
| Automatic retry torrent | `TorrentRetryAttempts` (default 1): resubmit whole torrent | **Must** ✅ (merge with acquisition blocklist: after N failures, blocklist release and grab next) |
| Delete download when in error | `DeleteOnError` minutes (0 off) | **Should** (merge with janitor failed/stalled cleanup) |
| Torrent maximum lifetime | `TorrentLifetime` minutes: mark error if provider never finishes (doesn't apply once complete) | **Must** ✅ (uncached-debrid timeout; merge with janitor stalled rules) |
| Post download action | No action / Remove from client and provider / Remove from provider / Remove from client (`FinishedAction`, default remove both) | **Must** ✅ (current behaviour: delete cloud copy after import) |
| Finished action delay | `FinishedActionDelay` minutes before cleanup | **Should** (wait until import confirmed rather than a timer: Matinee can key cleanup to import success) |
| Category default | `Category` per source | **Should** |

## Download clients (provider -> local disk)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Internal multi-connection downloader (Bezzad) | Parallel connections per file (`ParallelCount`, default 8), chunk count, buffer size (4 MiB), connection timeout (ms), per-download speed limit MB/s (`MaxSpeed`) and UI slider max, proxy server, bind to specific IP | **Must** (Matinee's own HTTP downloader with range-request parallelism and resume; speed limit should follow download windows) |
| Global speed limit slider | Navbar "Speed limit per download" MB/s, 0 = unlimited | **Must** ✅ (merge with qBit speed limits + download windows into one bandwidth control) |
| Maximum parallel downloads | `DownloadLimit` (default 2) torrents at once to host | **Must** ✅ |
| Aria2c downloader | Hands URLs to external aria2 via JSON-RPC (URL, secret, download path); "Test Aria2c connection" | **Skip** (internal downloader suffices) |
| Symlink downloader | Points at rclone mount of the debrid cloud (`RcloneMountPath`, `*` suffix searches subdirs); creates symlinks instead of downloading | **Later** (Matinee streams debrid over HTTPS directly; a WebDAV/rclone path could serve as a "Keep in cloud" library, but design downloads to disk) |
| Synology Download Station | Delegates downloading to a NAS | **Skip** (no Synology) |
| Download path / mapped path | Container path vs host path for *arr | **Must** ✅ (download path); mapped path **Skip** (no remote path mapping inside one app) |
| Minimum free disk space | `MinimumFreeSpaceGB`: pause downloads below it, resume at 2x; `DiskSpaceCheckIntervalMinutes`; banner "downloads paused due to low disk space" | **Must** ✅ (merge with janitor emergency free-space floor) |
| Download client log level | Separate verbose logging for the downloader | **Later** (unified log with per-component levels) |
| Speed tests | "Test Real-Debrid download speed" (provider -> host), "Test download folder write speed" | **Should** (status page diagnostics) |
| Test download path permissions | `TestPath` checks write access | **Should** (setup wizard) |

## Unpacking and post-processing

| Feature | What it does | Matinee relevance |
|---|---|---|
| Unpack archives | Extract RAR/ZIP after download; `UnpackLimit` concurrent (0 disables) | **Should** (DESIGN rejects archive-wrapped releases before grabbing; still handle legit multi-part RAR scene releases or TorBox zips. Decide policy) |
| Run program on torrent complete | `RunOnTorrentCompleteFileName` + args with %N name, %L category, %F content path, %R root path, %D save path, %C file count, %Z size, %I info hash | **Skip** (Matinee imports internally; generic webhook lives in unified notifications) |
| Statuses | Queued, Processing, WaitingForFileSelection, Downloading, Finished, Uploading, Error; per-file Download Queued/Started/Finished, Unpacking Queued/Started/Finished | **Must** ✅ (one status model shared with qBit torrents: queued, on provider (x%), downloading to disk, unpacking, importing, done, error) |

## Torrent list and detail pages

| Feature | What it does | Matinee relevance |
|---|---|---|
| Torrent table | Name, Category, Priority, Size, Seeders, Status (progress), Added, Downloads count; sortable | **Must** ✅ (merged Downloads list with qBit) |
| Bulk actions | Delete selected (with options: from client, provider, local files), retry selected, change settings for selected | **Must** |
| Torrent detail: General | Hash, added/files-selected/completed dates, category, priority, retry count, error, settings | **Should** |
| Torrent detail: provider info | Provider ID, name, size, host, split, progress, speed, seeders, status, added/ended, links and unrestricted links | **Should** (show provider-side progress for uncached items: "ready in ~N min") |
| Torrent detail: files and downloads | Each file: path, size, selected, link (copy), download status, retry count; "Click to download torrent file" | **Should** |
| Retry torrent / retry single download | `Retry`, `RetryDownload` | **Must** ✅ |
| Update settings on existing torrent | `Update` | **Should** |
| Live push | SignalR hub pushes torrent state | **Must** (Matinee websocket shared with qBit updates) |

## qBittorrent API emulation (for *arr)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Emulated endpoints | `/api/v2` and `/qbittorrent/api/v2`: auth/login+logout, app/version, webapiVersion, buildInfo, shutdown, preferences, setPreferences, defaultSavePath, torrents/info, count, files, properties, pause, resume, setShareLimits, delete, add, filePrio, setCategory, categories, createCategory, removeCategories, createTags, setForcestart, tags, topPrio, trackers, sync/maindata, transfer/info | **Skip** (Sonarr/Radarr replaced; Matinee's acquisition talks to its debrid layer directly). **Later**: an emulated qBit endpoint only if some leftover tool needs it during migration (DESIGN already exposes Torznab for the same reason) |
| Categories exposed via API | `Categories` comma list | **Skip** (internal) |
| *arr-specific defaults | Separate default set for torrents added via the API | **Skip** (one acquisition policy) |
| SABnzbd API emulation | Partial SAB API for NZB downloads | **Skip** (Usenet low priority; *arr replaced) |

## Settings > General and security

| Feature | What it does | Matinee relevance |
|---|---|---|
| Authentication type | Username+password or none (warning) | **Must** ✅ (Matinee's own auth/roles; kids must never reach download settings) |
| First-run setup | First credentials entered become the login; setup page for provider key | **Must** ✅ (merge into Matinee's setup wizard and import of existing rdtclient settings, DESIGN migration step) |
| Profile | Change username/password | **Must** ✅ (Matinee user management) |
| Log level | Serilog level (default Error); log file `rdtclient.log` | **Should** (unified log viewer) |
| Tracker enrichment list | URL of a tracker list appended to magnets/torrents, cached N minutes | **Should** (merge with qBit "automatically add trackers from URL": one setting applied to both qBit adds and debrid magnets) |
| Banned trackers | Keyword list; reject torrents from these trackers (private-tracker failsafe) | **Should** (merge with indexer/acquisition rules: never send private-tracker torrents to debrid) |
| Update checker | Notifies of new versions; can't be disabled for security-vulnerable versions | **Skip** (Nix-managed) |
| Base path | `BasePath`/`BASE_PATH` for subfolder hosting | **Skip** (deployment) |
| Database | SQLite `rdtclient.db` | **Note**: import its torrent history and settings during migration |

## Integration notes

- **One Downloads model.** qBittorrent torrents, debrid transfers (provider stage + local download
  stage + unpack) and later Usenet jobs should be one `Download` entity with a source (qbit /
  premiumize / alldebrid / ...), one status enum, one progress/ETA, one list page with the same
  filters (status, category, tag, source, error). The qBit sidebar filters (status, category, tag,
  tracker) become facets of that list. Each Download links to the catalog title/episode it is for.
- **One category and tag system.** Matinee categories/tags are canonical; for qBit they are synced
  to qBit categories/tags (qBit needs them for save paths and ATM); for debrid they map to the
  subfolder under `Downloads/debrid-*`. Do not let users create qBit-only categories that Matinee
  doesn't know about (or import them on sync). Tags also merge with the Sonarr/Radarr tag system
  and the janitor's keep tag.
- **One file-filter engine.** qBit "excluded file names" (globs), rdtclient include/exclude regex,
  minimum file size, "only available files", and the DESIGN rule rejecting exe/archive-wrapped
  releases should be one rule set applied (a) before grabbing (metadata from
  `torrents/fetchMetadata` or the debrid file list), (b) to qBit file priorities, (c) to debrid file
  selection. Show a preview of which files pass.
- **One retry/blocklist/cleanup engine.** rdtclient retry counts, DeleteOnError, TorrentLifetime,
  qBit stalled/errored states, tracker-error filters, and the janitor's failed-import/stalled rules
  and Sonarr/Radarr blocklist are the same idea: after N failures or T minutes, blocklist the release
  and grab the next best. Timeouts differ per source (uncached debrid can legitimately take hours).
- **One seeding/retention policy.** qBit global and per-category share limits (ratio, seeding time,
  inactive time, action) and rdtclient post-download actions (remove from provider/client) must be
  driven by the janitor/retention engine, never left to act independently, because qBit's
  "Remove with content" or rdtclient's delete could remove files that imports hardlink or that
  Keep mode still needs. Matinee should set qBit share action to Stop (or unlimited) and do removal
  itself.
- **One bandwidth control.** qBit global/alternative limits and scheduler, rdtclient per-download
  MB/s and max parallel downloads, and Matinee's download windows should be one settings page; the
  Hearth widget toggles "alternative speed" for both qBit and the debrid downloader at once. qBit's
  scheduler supports only one window per day-set, so if Matinee wants several windows it must drive
  `setSpeedLimitsMode` itself.
- **One free-space guard.** rdtclient MinimumFreeSpaceGB, qBit `free_space_on_disk`, and janitor's
  emergency free-space floor become one monitor that pauses debrid downloads, stops qBit
  (or pauseSession), and triggers retention.
- **One notifications system.** qBit email-on-completion and run-on-added/finished, rdtclient
  run-on-complete and update notices: replace with Matinee's notification engine (merge with *arr
  "On Grab/On Import/On Health Issue" and Seerr request notifications).
- **One log and health page.** qBit `log/main`, connection status, external IP, DHT nodes, listen
  port vs PIA forwarded port, interface binding; rdtclient provider rate limits, premium expiry,
  disk-space pause, speed tests. Health checks should include "qBit bound to VPN interface",
  "listen port = forwarded port", "qBit RSS/autorun disabled", "qBit share-limit action safe",
  "debrid key valid / premium not expiring", "not rate limited".
- **One magnet entry point.** Register Matinee as the browser magnet handler; a pasted magnet goes
  through the decision engine (cached on debrid? -> debrid; else qBit), replacing both the qBit and
  rdtclient handlers.
- **One watch folder (Later).** qBit `scan_dirs` and rdtclient Watch path merge into one Matinee
  watch folder that routes through the same decision engine.
- **Tracker enrichment** applies to both qBit adds and debrid magnets (one list URL + cache).
- **API emulation is not needed.** Because Matinee replaces Sonarr/Radarr, rdtclient's qBit/SAB
  emulation has no consumer. Keep it as a "Later" migration shim only if some tool still points at a
  qBit-style client.
- **Version gating.** Several qBit endpoints Matinee benefits from are recent (pauseSession,
  setSpeedLimits, pieceAvailability, downloadFile, share-limit params on categories). Read
  `app/webapiVersion` at connect and fall back (e.g. stop all instead of pauseSession; transfer
  setDownloadLimit/setUploadLimit instead of setSpeedLimits).
