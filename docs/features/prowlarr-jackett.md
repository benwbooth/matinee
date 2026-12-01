# Prowlarr and Jackett (indexer layer)

Sources: Servarr wiki source (github.com/Servarr/Wiki, `prowlarr/settings.md`, `indexers.md`, `search.md`, `history.md`, `system.md`, `supported.md`, `faq.md`, `cardigann-yml-definition.md`, all dated 2026-06), Jackett README, Jackett source (`ServerConfig.cs`, `ConfigurationData.cs`, `Content/index.html`), and the current deploy in `~/src/home-services` (docker-compose.yaml, media-stack/README.md).

**How the household uses them today** (from home-services): Prowlarr runs in the `pia-vpn` network namespace. Jackett runs on the LAN. Every Jackett TV/movie Torznab feed is added to Prowlarr as a Generic Torznab indexer (for example `jackett:9117/api/v2.0/indexers/dmhy/results/torznab`). Prowlarr full-syncs to Sonarr, Radarr and Sportarr. Sonarr and Radarr reach Prowlarr through `debrid-cache-proxy`, which marks releases Premiumize has cached. qBittorrent's official **Jackett search plugin** is installed and searches all Jackett indexers. No FlareSolverr container, no Usenet. Removing Jackett therefore also breaks the qBittorrent search tab unless Matinee replaces it (see Integration notes).

---

# Prowlarr

Prowlarr is the Servarr indexer manager. It holds the indexer configuration once (native C# indexers, Cardigann YAML definitions, Generic Newznab/Torznab/TorrentRSS). It pushes ("syncs") those indexers into Sonarr/Radarr/Lidarr/Readarr/etc. as Torznab/Newznab feeds that point back at Prowlarr. It proxies searches and grabs, and records history and stats for every query and grab. It also supports per-tag indexer proxies (HTTP/SOCKS4/SOCKS5/FlareSolverr), health checks with backoff, query and grab limits, a manual search page that can send results to its own download clients, notifications, backups and updates.

## Indexers > Indexer types

| Feature | What it does | Matinee relevance |
|---|---|---|
| Cardigann YAML indexers | Most public/semi-private/private trackers are YAML definitions run by the built-in Cardigann engine (HTML scraping, JSON, and XML response parsing; XML is Prowlarr-only). | **Must** ✅, the core of `matinee-indexers` |
| Native C# indexers | Sites with complex APIs/auth are hand-coded (for example several private trackers with JSON APIs, Newznab presets, and "Torznab" for other aggregators). | **Must** ✅ for any the household actually uses; otherwise **Later**. Audit `/srv/prowlarr` for C#-only ones in use |
| Generic Torznab | Add any Torznab feed by URL + API path + API key (currently used to chain Jackett feeds). | **Must** ✅ (keeps working with any external Torznab source and Jackett-only definitions) |
| Generic Newznab (+ presets for known Usenet indexers) | Add any Newznab feed. Redirect is forced on for all Usenet indexers. | **Later**, Usenet low priority |
| TorrentRSS (generic torrent RSS feed) | Add a plain torrent RSS feed. The FAQ says `guid`, `title` and `infohash` attributes are mandatory. | **Should** (cheap, useful for niche RSS sources) |
| Indexer privacy (public / semi-private / private) | Each definition declares its type; shown and filterable in the Add dialog. | **Must** ✅ (drives defaults such as redirect, proxying, and seeding rules) |
| Protocol (torrent / usenet) | Each indexer is one protocol; search can select all of one protocol. | **Must** ✅ (torrent); usenet **Later** |
| Add Indexer dialog | Searchable list of every available definition, filterable by protocol, language, privacy and categories; links to the request site for missing ones. | **Must** ✅ |
| Add an indexer that is currently down | Disable, save, force save, then re-enable (FAQ workaround so a failing test does not block saving). | **Should**: Matinee should allow "save anyway" with a warning |
| "Indexers Have No Definition" / "Obsolete" | Health errors when a definition was removed upstream, converted YAML<->C#, or the site asked to be removed (for example AudioBookBay, RARBG shutdown). | **Must** ✅: show stale/removed definitions clearly after a definitions update |
| Indexer info modal | Shows internal id, description, encoding, language, site URL, the Prowlarr Torznab/Newznab URL for that indexer, and its capabilities. | **Should** |

## Indexers > Per-indexer settings

| Feature | What it does | Matinee relevance |
|---|---|---|
| Name | Display name. Synced to apps with a "(Prowlarr)" suffix. | **Must** ✅ |
| Enable | Turns the indexer on or off. | **Must** ✅ |
| URL / base URL picker | Choose among the definition's known mirror domains; legacy domains are migrated automatically. | **Must** ✅ (trackers move domains often) |
| Credentials (definition-defined) | Fields come from the definition: username/password, API key, RSS key/passkey, session id, cookie string, user agent, PIN, and so on. | **Must** ✅; store encrypted, never show in the UI after saving |
| Definition-defined options | Checkboxes/selects such as freeleech only, sort order, category filters, "add itorrents links", "strip Russian letters". | **Must** ✅ (rendered generically from the YAML `settings:` block) |
| Redirect | Hands the app the indexer's own grab link instead of proxying the download through Prowlarr. Forced on for Usenet; optional for torrents and only needed for a few trackers to avoid bans. | **Should** (internally Matinee always fetches itself; matters only for the exposed Torznab endpoint) |
| Download link type / Prefer Magnet URL | Choose a magnet or .torrent link when a site offers both. | **Must** ✅: debrid wants magnets/infohashes, qBittorrent can take either |
| Sync Profile | Selects RSS/automatic/interactive enablement and minimum seeders for the synced app indexers. | **Must** ✅ as Matinee-internal flags: "use for RSS", "use for automatic search", "use for interactive search". Merge with the Sonarr/Radarr indexer settings |
| API Path (advanced) | Path of the Newznab/Torznab API, usually `/api`. | **Must** ✅ for Generic Torznab |
| Additional Parameters (advanced) | Extra query parameters appended to every request. | **Should** |
| VIP Expiration | Date the account's VIP status ends; health warning 7 days before, error after. | **Should** (private trackers with VIP/donor perks) |
| Tags | Link the indexer to proxies, apps and download clients, or just organise. | **Must** ✅: one global tag system |
| Query Limit / Grab Limit / Limits Unit (Day/Hour) | Stop querying or grabbing once the site's API/grab cap is reached for the period. | **Must** ✅ (debrid-heavy auto search can burn API limits fast) |
| Seed Ratio / Seed Time / Pack Seed Time | Per-indexer seeding goals passed to the app (pack = season/discography). | **Must** ✅ for private trackers going to qBittorrent; N/A for debrid. Merge with Sonarr/Radarr per-indexer seed settings and the janitor's retention rules |
| Apps Minimum Seeders | Minimum seeders for the app to grab from this indexer. | **Must** ✅. Merge with the release-decision rules (Sonarr/Radarr) |
| Indexer Priority (1-50, default 25) | Tie-breaker between equal releases; synced to the apps. | **Must** ✅. Merge with the acquisition scoring |
| Download Client | Which download client Prowlarr's own manual grabs from this indexer use. | **Should**: in Matinee, "preferred download route" per indexer (debrid vs qBittorrent; private trackers must go to qBittorrent, not debrid) |
| Test | Run a test query (with login) before saving; must return results with categories to sync. | **Must** ✅ |

## Indexers > Index page and bulk actions

| Feature | What it does | Matinee relevance |
|---|---|---|
| Indexer list (table) | Columns include protocol, privacy, priority, sync profile, tags, added date, capabilities, VIP expiry, and status (enabled, disabled, failing). | **Must** ✅ |
| Sort / filter / custom filters | Filter by protocol, privacy, tag, status, and other fields. | **Should** |
| Select mode / bulk edit | Multi-select to enable/disable, set priority, sync profile, tags, seed ratio/time, or delete. | **Should** |
| Test All Indexers | Tests every indexer at once. | **Must** ✅ |
| Sync App Indexers / Test All Apps | Buttons on the Apps page. | **Skip**: no external Arrs after migration |

## Indexers > Cardigann definition format and community repo

| Feature | What it does | Matinee relevance |
|---|---|---|
| Community definitions repo | YAML definitions live in **github.com/Prowlarr/Indexers** under `definitions/v<N>/*.yml`, one folder per Cardigann schema version, each with a `schema.json`. Prowlarr downloads them at runtime (the "Refresh Indexer Definitions" task). Jackett ships its own copy in `src/Jackett.Common/Definitions/*.yml` inside each Jackett release. The two sets are related but have diverged. | **Must** ✅: pin a version of Prowlarr/Indexers (current active schemas v10 and v11), update with a button or job, and validate each file against `schema.json` |
| Schema versions | The wiki lists v1-v9 as deprecated and v10/v11 as active. v10 added the `info_cookie`, `info_flaresolverr` and `info_useragent` setting types. v11 added `info_category_8000` and login `selectorinputs`/`getselectorinputs`. | **Must** ✅: implement v11 (and v10, which is a subset) |
| Custom definitions folder | `Definitions/Custom/*.yml` in the app data folder; id and filename must be unique. The definition is cached briefly. | **Must** ✅ (lets Ben fix a broken site without waiting for upstream) |
| Header fields | `id`, `replaces` (old ids), `name`, `description`, `language`, `type` (public/semi-private/private), `encoding`, `followredirect`, `testlinktorrent`, `requestDelay` (seconds between requests), `links` (first is the default), `legacylinks`, `certificates` (SHA-1 pins for bad TLS). | **Must** ✅ |
| `caps` | `categorymappings` (tracker id -> Newznab cat, desc, default), `modes` (search, tv-search, movie-search, music-search, book-search, each with supported params such as q, season, ep, imdbid, tvdbid, tmdbid, tvmazeid, traktid, doubanid, rid, year, genre, artist, album, author, title), and `allowrawsearch`. | **Must** ✅ |
| `settings` | User-facing fields: text, password, checkbox, select, info, and the special `info_*` types. `multi-select` appears in the schema but throws in Prowlarr. | **Must** ✅ |
| `login` | Methods: `post`, `get`, `form` (fetch the page, fill the HTML form, supports `selectors: true` dynamic names, `selectorinputs`/`getselectorinputs` for CSRF tokens), `cookie` (user-pasted cookie), and image/text `captcha`. Also `inputs`, `headers`, `error` selectors with message rewrites, and a `test` path plus selector to confirm the login. | **Must** ✅. Captcha login needs a UI that shows the image and accepts the answer; Jackett supports this, Prowlarr less so (unsure how fully). **Should** |
| `search` | `paths` (per-category path selection with `!` negation, method get/post, `followredirect`, per-path `inputs`, `inheritinputs`), global `inputs` (with `$raw`), `headers`, `keywordsfilters`, `allowEmptyInputs`, `error` selectors, `preprocessingfilters`, `rows` (selector, `after`, `remove`, `dateheaders`, `count`, `multiple`, `missingAttributeEqualsNoResults`), and `fields`. Response type can be HTML, JSON or XML (`response: type: json`). | **Must** ✅ |
| Result `fields` | title, details, download, magnet, infohash, category / categorydesc, size, files, seeders, leechers, grabs, date, poster, description, imdb / imdbid, tmdbid, tvdbid, rageid, tvmazeid, traktid, doubanid, genre, year, downloadvolumefactor, uploadvolumefactor (freeleech/double-up), minimumratio, minimumseedtime. Each field can be `optional`, and has `default` and `text` templates. | **Must** ✅: infohash and magnet are essential for the debrid cache check |
| `download` block | How to get the .torrent or magnet from a details page: `selectors` with `attribute` and `usebeforeresponse`, `infohash` (hash + title selectors that build a magnet), `before` (a request to run before downloading, e.g. "thanks"), and `method`/`headers`. | **Must** ✅ |
| Template engine | Go-template subset: `{{ .Config.x }}`, `.Keywords`, `.Query.*` (IMDBID, TMDBID, TVDBID, Season, Ep, Year, Artist, Album, Author, Title, Genre, and others), `.Categories`, `.Today.Year`, `.True` / `.False`, `if/else/and/or/eq/ne`, `range` (with index), `join`, `re_replace`. | **Must** ✅ (must match Go/Cardigann semantics exactly so community files work unchanged) |
| Filters | querystring, prepend, append, tolower, toupper, replace, split, trim, regexp, re_replace, validate, dateparse, timeparse, timeago, reltime, fuzzytime, htmldecode, htmlencode, urldecode, urlencode, validfilename, diacritics, jsonjoinarray, hexdump, strdump. | **Must** ✅ (every filter; dateparse uses Go layouts, timeago/fuzzytime need care) |
| Python schema validator | The wiki recommends a Python validator for definitions (AJV is the legacy option). | **Later** (a Rust `jsonschema` check of the pinned set in CI would replace it) |

## Indexers > Categories and capabilities

| Feature | What it does | Matinee relevance |
|---|---|---|
| Standard Newznab/Torznab categories | 1000 Console, 2000 Movies (+subcats), 3000 Audio, 4000 PC, 5000 TV (+ 5070 Anime, 5060 Sport, and others), 6000 XXX, 7000 Books, 8000 Other. | **Must** ✅ |
| Custom categories (100000+) | Each indexer's own categories map into the standard tree. Searching a standard category also searches the mapped custom ones. Custom categories are shown for fine tuning. | **Must** ✅ |
| Category-8000 dependence notice | `info_category_8000`: warns that a site puts everything in "Other", so category filters lose results. | **Should** |
| Capabilities-based routing | Only send ID-based queries (imdbid/tvdbid/tmdbid…) to indexers that support them; otherwise fall back to a text query (title + SxxEyy / year). | **Must** ✅ (this decides result quality) |
| Supported search params shown per indexer | Visible in the info modal and the list. | **Should** |
| `t=caps` endpoint | Standard caps XML per indexer. | **Must** ✅ for the exposed Torznab endpoint |

## Settings > Indexer Proxies

| Feature | What it does | Matinee relevance |
|---|---|---|
| HTTP proxy | Host/port/user/password; applied to indexers with a matching tag. | **Must** ✅ (the vpn-proxy tinyproxy route; Matinee's design sends all indexer traffic through it) |
| SOCKS4 / SOCKS5 proxy | Same as HTTP, SOCKS. | **Should** |
| FlareSolverr proxy | Host and request timeout (1-180 s, default 60). Used **only** when Cloudflare is detected **and** the indexer shares a tag with it; disabled if it has no tags. | **Must** ✅ (keep FlareSolverr as an external helper per the design. It is not deployed today; adding it is a deploy task) |
| Per-tag scoping | Each proxy applies only to indexers with the same tag. | **Must** ✅ (but Matinee's default is "everything via the VPN proxy, fail closed"; per-tag selects FlareSolverr or an alternate proxy) |
| Proxy health check | "Indexer proxies are unavailable due to failures" health item, plus a test button. | **Must** ✅. Merge with VPN/vpn-proxy health on the status page |
| Cookie/User-Agent hand-off | `info_cookie` / `info_useragent` explain how to copy a browser cookie and UA when a site cannot be logged into automatically (FAQ "Finding Cookies"). | **Must** ✅ (private trackers with Cloudflare or 2FA). The cookie must be used with the same UA |

## Settings > Apps (sync to *Arr)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Application types | LazyLibrarian, Lidarr, Mylar, Radarr, Readarr, Sonarr, Whisparr. | **Skip**: Sonarr/Radarr are inside Matinee |
| Sync Level: Disabled / Add and Remove Only / Full Sync | Controls how indexers are mirrored into each app. Full Sync overwrites name, RSS/auto/interactive flags, priority, implementation, base URL, API path, API key, categories, seed settings, and similar fields. | **Skip** as an external sync. Internally, every indexer is available to every Matinee acquisition module (movies, TV, sports) automatically |
| Per-app Sync Categories (advanced) | Only sync indexers that support the chosen categories (TV-only indexers never reach Radarr). | **Must** ✅ as an internal rule: TV queries go only to TV-capable indexers, movie queries to movie-capable ones, sports to sport-capable ones (Sportarr) |
| Anime sync categories (Sonarr app) | Separate anime category list for Sonarr. I believe Prowlarr also offers "Sync Anime Standard Format Search"; not verified from the docs read. | **Must** ✅ internally: anime category routing (dmhy and bangumi-moe are in use today). Merge with Sonarr anime handling |
| Tags on apps | Only indexers with the tag sync to that app. | **Should** internally: "this indexer only for sports/anime/kids". One tag system |
| Prowlarr Server / Application Server / API key | URLs and key for the sync. | **Skip** (internal) |
| Sync Profiles | Name, Enable RSS, Interactive, Automatic, Minimum Seeders. | **Must** ✅ as per-indexer flags (see the per-indexer table) |
| Application health/backoff | "Applications are unavailable due to failures" (+ more than 6 h). | **Skip** (no external apps). During migration, see the exposed Torznab endpoint |
| Exposed per-indexer Torznab/Newznab feed | `/{id}/api?t=…&apikey=` (key in the query or the `X-Api-Key` header). Prowlarr deliberately has **no** aggregate endpoint. | **Should**: Matinee exposes Torznab for migration and for other tools (design section 7) |

## Search (manual search page)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Query box with search types | Basic, TV, Movie, Audio, Book. ID tokens such as `{TvdbId:71663} {Season:32}`, `{ImdbId:…}`, `{TmdbId:…}`. | **Must** ✅ (admin "raw search" page). Merge with the Sonarr/Radarr interactive search, which adds scoring |
| Indexer picker | Pick indexers, or all Torrents / all Usenet. | **Must** ✅ |
| Category picker | Top-level categories select all their subcategories. | **Must** ✅ |
| Results table | Protocol, age, title, indexer, size, files, grabs, seeders/peers, categories, indexer flags (freeleech and similar). Column chooser, sort, custom filters. | **Must** ✅, plus Matinee-specific columns: debrid cached, parsed quality, score/rejections |
| Grab (single) | Sends the release to the configured download client with Prowlarr's category. Such grabs then need a manual import in the app. | **Must** ✅: in Matinee, "grab to debrid / qBittorrent" from search, optionally attached to a library item so import works |
| Bulk grab | Select multiple results, then Grab Releases. | **Should** |
| Download locally / copy magnet | Save the .torrent, or open/copy the magnet. | **Should** |
| Search REST API | `/api/v1/search?query=&indexerIds=(-1 usenet, -2 torrents)&categories=&type=`. | **Must** ✅ (Matinee's own API; the web, desktop and Hearth clients use it) |

## Settings > Download Clients (for Prowlarr's own grabs)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Torrent clients | Aria2, Deluge, Download Station, Flood, Freebox, Hadouken, qBittorrent, rTorrent, Torrent Blackhole, Transmission, uTorrent, Vuze. | qBittorrent **Must** ✅ (already in the design); others **Skip** (not used) |
| Usenet clients | NZBGet, NZBVortex, Pneumatic, SABnzbd, Download Station, Usenet Blackhole. | **Later**, Usenet low priority |
| Settings | Name, enable, host, port, SSL, URL base, user/pass/API key, category, item priority, initial state (qBittorrent "Forced"), client priority with round-robin between equals. | **Must** ✅ (merge into the single Matinee download-client system with debrid providers, in Premiumize > AllDebrid > qBittorrent order) |
| Not synced to apps | Prowlarr's download clients are separate from the apps' clients. | **Skip**: Matinee has one download system |
| Health: clients unavailable due to failures; indexers pointing at an invalid/disabled client | Health items. | **Must** ✅ (merge with the global health system) |

## History

| Feature | What it does | Matinee relevance |
|---|---|---|
| Event log per query/grab | Types: indexer query, RSS, release grabbed, auth (login), info/caps query. Each shows indexer, query, categories, source app, elapsed time, success, and result count. | **Must** ✅ (debugging why a title was not found is a top need) |
| Details modal | Exact query parameters sent to each indexer, number of results, grab title. | **Must** ✅ |
| Filters | By event type, indexer, success. | **Should** |
| Options | Columns, page size, history retention days (cleanup task). | **Should** (one retention setting for all histories) |
| Clear history | Wipes history and stats. | **Should** |

## Stats

| Feature | What it does | Matinee relevance |
|---|---|---|
| Per-indexer stats | Average response time, number of queries, grabs, failed queries, failed grabs, RSS queries, auth queries. Shown as charts. | **Must** ✅ (the FAQ says to prune slow or useless indexers by looking at stats) |
| Per-user-agent (app) stats | Queries/grabs per calling app. | **Later** (Matinee modules: movies, TV, sports, manual, Stremio-style instant) |
| Per-host stats | Queries/grabs per indexer host. | **Later** |
| Date range and tag/indexer filters | Restricts the stats window. | **Should** |
| Reset stats | Via the history cleanup + housekeeping tasks (no direct button). | **Should**: give it a real button |

## Health, backoff and rate limits

| Feature | What it does | Matinee relevance |
|---|---|---|
| Indexer failure backoff | After failures (DNS, proxy/VPN, auth, site errors, or failed .torrent fetch) the indexer is skipped for escalating periods up to 24 h. Running Test re-checks it. | **Must** ✅ (with a "retry now" button, and VPN-down failures not counted against the indexer) |
| "Unavailable for more than 6 hours" | Escalated health item. | **Must** ✅, and notify |
| Per-definition `requestDelay` | Minimum seconds between requests to a site. | **Must** ✅ |
| Query/grab limits per day/hour | See the per-indexer table. | **Must** ✅ |
| Cloudflare detection | Detects CF challenge pages and switches to FlareSolverr if tagged; otherwise reports a clear error. | **Must** ✅ |
| Login session reuse / re-login on expiry | Cardigann keeps cookies and logs in again when the `test` check fails. | **Must** ✅ (persist cookies across restarts) |
| No indexers enabled | Health error. | **Must** ✅ |
| VIP expiring/expired | Health warning/error. | **Should** |
| System health checks | New update available, update folder not writable, signalR (websocket) unreachable, proxy fails to resolve/test, system time off by more than 1 day, API key too short, Allowed Hosts not configured. | Merge with the global Matinee health page. **Must** ✅ for proxy and time checks; the rest **Skip** (Docker updates, own websocket) |
| Notifications failing | Notification providers back off on failure, with a health item. | **Must** ✅, merged with the global notifications |

## Settings > Notifications (Connect)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Providers | Apprise, Custom Script, Discord, Email, Gotify, Join, Mailgun, Notifiarr, Ntfy, Prowl, Pushbullet, Pushcut, Pushover, SendGrid, Signal, Simplepush, Slack, Telegram, Twitter, Webhook. | **Should**: merge with the Sonarr/Radarr/Seerr notifications. Matinee has Web Push and Hearth; add Webhook, ntfy and Email at most |
| Triggers | On Release Grab (+ include manual grabs), On Health Issue, On Health Restored (+ include warnings), On Application Update. | Health issue/restored **Must** ✅ (admin only); grab **Should** (merge with the Radarr/Sonarr "On Grab"); app update **Skip** |
| Tags on notifications | Limit a notification to tagged indexers. | **Later** |

## Settings > Tags

| Feature | What it does | Matinee relevance |
|---|---|---|
| Tags page | List tags, show what uses each (indexers, proxies, apps, notifications, download clients), delete unused ones. | **Must** ✅: one global tag system shared by all modules |

## Settings > General

| Feature | What it does | Matinee relevance |
|---|---|---|
| Host: bind address, port, URL base, allowed hosts, instance name, application URL, SSL | Server binding and reverse-proxy settings. | Merge with Matinee's global server config (DuckDNS + DNS-01 cert); **Must** ✅ once globally |
| Security: auth method (None/Forms/External), auth required (all / disabled for local), API key, certificate validation (enabled / disabled for local / disabled), trusted networks, CGNAT trust | Access control. | Merge with Matinee accounts. **Must** ✅: API key for the exposed Torznab endpoint, and a TLS validation setting for indexers with bad certs (also the definition `certificates` pins) |
| Proxy (global): type HTTP/SOCKS4/SOCKS5, host, port, user/pass, ignored addresses, bypass for local | Global outbound proxy for all of Prowlarr's traffic. | **Must** ✅ (the vpn-proxy route; Matinee scopes it to indexers and torrent sites, with debrid and metadata direct, and fails closed) |
| Logging: level (Info/Debug/Trace), size limit | Rotating logs. | Merge with global logging. **Must** ✅ |
| Analytics | Anonymous telemetry. | **Skip**, no telemetry |
| Updates: branch, automatic, mechanism (built-in/script/docker) | Self-update. | **Skip** (Nix/Docker deploy); definitions updates are separate and **Must** ✅ |
| Backups: folder, interval (7 d), retention (28 d); manual backups kept forever | DB+config zip backups. | Merge with global Matinee backups. **Must** ✅ (indexer credentials and cookies are in it, so it must be private) |

## Settings > UI

| Feature | What it does | Matinee relevance |
|---|---|---|
| Date formats, 12/24 h time, relative dates | Display preferences. | Merge with the global UI. **Should** |
| Theme, colour-impaired mode | Styling. | Merge with the global UI. **Should** |
| UI language | Translation. | **Later** |
| Show/Hide Advanced | Hides advanced fields. | **Should** (fits the beginner-friendly preference) |

## System

| Feature | What it does | Matinee relevance |
|---|---|---|
| Status | Health list, disk space, about (version, paths, DB, runtime), links. | Merge with the Matinee status page. **Must** ✅ |
| Tasks: scheduled list with "run now" | Application Check Update, Backup, Check Health, Clean Up History, Housekeeping, Messaging Cleanup, **Refresh Indexer Definitions**, Sync Application Indexers. | Merge with the job queue (design: "Tasks" page). **Must** ✅: refresh definitions, check health, history cleanup, backup, housekeeping |
| Queue | Running/queued/recent tasks with durations. | **Must** ✅ (job queue UI) |
| Backup page | Backup now, restore from zip, list/delete backups. | **Must** ✅, merged |
| Updates page | Changelog and install. | **Skip** (deploy via Nix/Docker) |
| Events | Warning/error event log in the UI. | **Must** ✅, merged |
| Log files | Download app/update log files. | **Should**, merged |

## API

| Feature | What it does | Matinee relevance |
|---|---|---|
| REST API v1 | Indexers, schema, test, search, history, stats, tags, proxies, apps, download clients, notifications, system/health/tasks/backups. Uses the `X-Api-Key` header. | **Must** ✅ (Matinee's own API; not Prowlarr-compatible) |
| Per-indexer Newznab/Torznab endpoints | `/{id}/api` and `/{id}/download` (proxied grab). | **Should** (exposed Torznab) |
| Real-time UI updates (signalR) | Live UI refresh. | Merge with Matinee's live event stream. **Must** ✅ |

---

# Jackett

Jackett is the older indexer proxy (C#/.NET). It translates Torznab (and TorrentPotato) requests into tracker-specific scraping, using its own built-in definitions (C# and Cardigann YAML) bundled with each release. It has a single-page dashboard to add, configure, test and search indexers, a manual search page, optional blackhole saving, a results cache, a global FlareSolverr setting, a global proxy, and "meta" indexers: **all** (aggregate) and **filter** (tag/type/language/status expressions). Unlike Prowlarr it does not push to apps, and it has no history/stats UI.

## Dashboard > Configured indexers

| Feature | What it does | Matinee relevance |
|---|---|---|
| Configured indexer table | Name, type (public/semi/private), language, tags, last error, and per-row buttons: Copy Torznab Feed, Copy Potato Feed, Copy RSS Feed, Search, Configure, Test, Delete. | **Must** ✅ (list/test/configure). Copy feed **Should** (exposed Torznab) |
| Filters dropdown on the list | Filter configured indexers (by type/tag/status). | **Should** |
| Test All | Tests every configured indexer and shows errors inline. | **Must** ✅ |
| Last error display | Hover shows the last error for a failing indexer. | **Must** ✅ (merge with health/backoff) |
| Add indexer dialog | Lists unconfigured indexers with type, language, categories and description; filterable; **bulk add selected** (handy for public trackers). | **Must** ✅ for add; bulk add **Should** |
| Indexer config dialog | Fields: strings, passwords, bools/checkboxes, single and multi selects, info text, **captcha/display image**, hidden data, **alternative site links** (mirror picker), Site Link, and **Tags** (always last). | **Must** ✅; captcha image entry **Should** |
| Cookie-based login | `CookieHeader` stored per indexer; many private sites take a pasted cookie (and user agent) when the scripted login fails or the site uses 2FA. | **Must** ✅ |
| 2FA / OTP | Some native indexers expose a 2FA code field; most Cardigann sites with 2FA rely on a pasted cookie. I have not verified which ones have a TOTP field. | **Should**: support the cookie route; a TOTP secret field is a nice-to-have |
| Per-indexer tags | Free-form tags (A-Za-z0-9-._~) used by filter indexers. | **Must** ✅, one global tag system |

## Torznab API

| Feature | What it does | Matinee relevance |
|---|---|---|
| Per-indexer Torznab | `/api/v2.0/indexers/<id>/results/torznab/api?apikey=…`. | **Should** (exposed Torznab; Jackett-path compatibility makes migration of other consumers drop-in) |
| `t=caps` | Search modes and parameters per indexer. | **Must** ✅ |
| `t=indexers` (`configured=true/false`) | Lists all indexers and their caps. | **Should** |
| Search modes and params | `search` (q); `tvsearch` (q, season, ep, imdbid, tvdbid, rid, tmdbid, tvmazeid, traktid, doubanid, year, genre); `movie` (q, imdbid, tmdbid, traktid, doubanid, year, genre); `music` (q, album, artist, label, track, year, genre); `book` (q, title, author, publisher, year, genre); plus `cat`, `limit`/`offset`, and `cache=false`. | **Must** ✅ (same query model as Prowlarr) |
| Torznab result attributes | seeders, peers, grabs, size, files, infohash, magneturl, category, imdb/tmdb/tvdb ids, genre, poster/coverurl, downloadvolumefactor, uploadvolumefactor, minimumratio, minimumseedtime. | **Must** ✅ |
| JSON results API | `/api/v2.0/indexers/<id or all>/results?apikey=&Query=&Category[]=&Tracker[]=` (used by the web UI and by qBittorrent's Jackett search plugin). | **Should**: the qBittorrent search plugin depends on it. Either keep a compatible endpoint or drop the plugin because Matinee's own search page replaces qBittorrent's search tab |
| Download proxy `/dl/<indexer>/?jackett_apikey=&path=&file=` | Grabs go through Jackett so private cookies/passkeys stay server-side. | **Must** ✅ in principle: Matinee fetches the .torrent itself via the VPN proxy and never exposes tracker credentials to clients |

## Aggregate and filter indexers

| Feature | What it does | Matinee relevance |
|---|---|---|
| `all` aggregate indexer | `/api/v2.0/indexers/all/results/torznab` queries every configured indexer. Limits: no per-indexer categories, mixed modes, no custom (100000+) categories, slowest indexer sets latency, 1000-result cap. | **Must** ✅ internally: Matinee search fans out to all capable indexers, with per-indexer timeouts, streaming partial results and caps routing. Exposed aggregate **Should** (for Stremio-style "instant" lookups by other tools) |
| Filter indexers | `/api/v2.0/indexers/<filter>/results/torznab`, where the filter is `type:`, `tag:`, `lang:`, `test:passed/failed`, or `status:healthy/failing/unknown`, combined with `!` (not), `+` (and), `,` (or). Example: `tag:group1,!type:private+lang:en`. | **Should**: the same expression model for internal "indexer sets" (for example "anime", "kids-safe", "public only") and for the exposed endpoint. Merge with tags |

## Manual search page

| Feature | What it does | Matinee relevance |
|---|---|---|
| Search form | Query, tracker multi-select, category multi-select. | **Must** ✅ (same page as the Prowlarr search, merged) |
| Results table | Published date, tracker, name, size, files, category, grabs, seeders, leechers, DownloadVolumeFactor, UploadVolumeFactor; client-side filter box; sortable. | **Must** ✅ |
| Row actions | Download locally (.torrent), Download locally (magnet), **Save to server blackhole directory**, open details. | Download/magnet **Should**; "send to debrid/qBittorrent" **Must** ✅ (Matinee equivalent of blackhole) |
| Saved search presets | The search page has a saved-presets control (`jackett-search-saved-presets`); behaviour not verified. | **Later** |
| View cached releases | "Show releases" lists the results recently cached from all indexers. | **Later** (a "recent releases" or RSS view across indexers; useful for Follow mode) |

## Blackhole

| Feature | What it does | Matinee relevance |
|---|---|---|
| Blackhole directory (server setting) | A manual "save to blackhole" writes the .torrent into a folder watched by a client. There is also a `/bh/` endpoint. | **Skip**: replaced by sending directly to debrid or qBittorrent |

## TorrentPotato

| Feature | What it does | Matinee relevance |
|---|---|---|
| TorrentPotato API per indexer (Copy Potato Feed) | Legacy CouchPotato JSON search format. The README lists it but gives no details. | **Skip**, CouchPotato not used |
| RSS feed per indexer (Copy RSS Feed) | Plain RSS of the indexer's latest releases. | **Later** |

## Server configuration (dashboard settings)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Admin password | Single password for the dashboard; logout button. | Merge with Matinee accounts (owner/admin role). **Must** ✅ |
| API key (copy) | One API key for all Torznab feeds. | **Must** ✅ (for the exposed endpoint; separate per-consumer keys **Should**) |
| Server port / local bind address / external access (`AllowExternal`) | Networking; local-only by default with a "warning external access" banner. | Merge with the global server config |
| Allow CORS | Lets browser clients call the API. | **Skip** (Matinee is same-origin) |
| Base path override / base URL override | Reverse proxy path and the URL used in generated links. | Merge with global config. **Must** ✅ once |
| Blackhole directory | See above. | **Skip** |
| Proxy: type (disabled/HTTP/SOCKS4/SOCKS5), URL, port, username, password | One global proxy for all indexer traffic (proxy-warning banner when misconfigured). | **Must** ✅ (the vpn-proxy route). Merge with the Prowlarr proxies into one proxy model |
| FlareSolverr API URL + max timeout (ms, default 55000) | One global FlareSolverr, used when a Cloudflare challenge is detected. | **Must** ✅ (single FlareSolverr; tag-scoping as in Prowlarr is a refinement) |
| OMDb API key + URL | Resolves an IMDb id to a title for aggregate searches on indexers that cannot search by id. | **Must** ✅ in effect: Matinee has its own metadata (TMDB/TVDB), so id->title->text-query fallback comes from the catalog, not OMDb. Merge with the metadata providers |
| Cache enabled / TTL (2100 s) / max results per indexer (1000) | Caches results to cut repeated queries and avoid bans. | **Must** ✅ (short-TTL result cache per indexer+query; needed when several Matinee features ask the same thing) |
| Updates: disable auto update, update to pre-release, check now (trigger updater) | App self-update; definitions arrive only with new Jackett releases. | **Skip** self-update; definitions refresh **Must** ✅ (see Prowlarr) |
| Enhanced logging + view logs | Toggle verbose logging; log viewer in the UI; `log.txt`; `-l` logs raw requests/responses, `-t` tracing. | **Must** ✅: per-indexer debug logging of raw requests/responses (with secrets redacted) is how broken definitions get fixed |
| Ignore SSL errors (`-n`) | CLI flag. | Merge with the certificate validation setting |
| Web client choice (`-c` automatic/httpclient/httpclient2) | HTTP stack selection. | **Skip** |
| Windows service / tray, Mono, platform installers | Platform packaging. | **Skip** |

## Definitions

| Feature | What it does | Matinee relevance |
|---|---|---|
| Bundled definitions | Jackett's YAML lives in `src/Jackett.Common/Definitions/*.yml`, plus C# indexers in `src/Jackett.Common/Indexers/`. They update only by upgrading Jackett (near-daily releases). | **Should**: some sites exist only in Jackett. Matinee should be able to load Jackett-dialect YAML too (mostly compatible; Prowlarr adds XML responses and v10/v11 fields), or keep Generic Torznab to a Jackett container for the few holdouts |
| Custom definitions | Jackett also loads user YAML from its config `cardigann/definitions` folder (I believe; not verified in this pass). | **Must** ✅ (same custom-folder feature as Prowlarr) |
| Categories list | The Jackett wiki "Jackett-Categories" page is the canonical Newznab category list that definitions reference. | **Must** ✅ |

---

## Integration notes

1. **One indexer engine, two definition sources.** Matinee's `matinee-indexers` runs Cardigann v11 YAML from a pinned Prowlarr/Indexers release (with schema validation) plus a custom folder. It should also accept Jackett-dialect YAML for sites only Jackett has. Generic Torznab/TorrentRSS cover everything else (including a leftover Jackett container if one site needs a C# Jackett indexer). Show for each indexer which source and version it came from, and flag definitions that were removed or made obsolete after an update.
2. **No "app sync".** Prowlarr's Apps/Sync Profiles collapse into per-indexer flags (RSS / automatic / interactive / min seeders / priority / seed goals) that the movie, TV and sports acquisition modules (Radarr/Sonarr/Sportarr replacements) read directly. Categories-per-app becomes capability routing: TV queries go to TV-capable indexers, sports to 5060-capable ones, anime to anime-capable ones. Sonarr/Radarr per-indexer settings (priority, seed ratio, min seeders, tags, "required/ignored" terms) live on the **same** indexer record, not on a second copy.
3. **One proxy and network model.** Prowlarr per-tag proxies, Prowlarr global proxy, Jackett global proxy, Jackett FlareSolverr and Prowlarr FlareSolverr become: default route = vpn-proxy (fail closed); an optional per-tag override (alternate proxy or FlareSolverr); FlareSolverr used only on Cloudflare detection; cookies and UA stored with the indexer. Proxy health feeds the same status page as VPN health and qBittorrent port forwarding.
4. **One release model with debrid awareness.** Every Torznab/Cardigann result is normalised into one release type (title, size, infohash, magnet, seeders, freeleech factors, ids, indexer, flags). Infohash extraction (field, magnet, or a one-time .torrent fetch, cached as `debrid-cache-proxy` does today) feeds the Premiumize instant-availability check. Private-tracker releases must be routed to qBittorrent only (never to debrid) and honour the seed ratio/time; that rule belongs on the indexer record.
5. **One search page.** Prowlarr Search, Jackett manual search, Sonarr/Radarr interactive search and qBittorrent's search tab (the Jackett plugin) become one Matinee search. In raw mode it gives indexer/category/type selection, ID tokens and bulk grab. In title mode (attached to a library or catalog item) it adds parsed quality, scores, rejection reasons, cached-on-debrid status and grab-to-route. Its result cache uses Jackett-like TTL semantics.
6. **One health/backoff system.** Indexer failure backoff (up to 24 h), 6 h escalation, query/grab limits, `requestDelay`, VIP expiry, definition-obsolete, proxy failure, download-client failure and notification failure all surface on one health page. They feed one notification pipeline (Web Push / Hearth / optional webhook-ntfy-email), shared with Sonarr/Radarr/Seerr/janitor events. VPN-down errors must not count against indexers.
7. **One history/stats store.** Indexer queries, RSS, auth and grabs (Prowlarr History + Stats) share one event store with the acquisition history (Sonarr/Radarr history) and download history. Stats per indexer (queries, grabs, failures, average response time, and ideally "grabs that were imported") make pruning possible. One retention setting.
8. **One tag system**, used by indexers, proxies, filter-style indexer sets (Jackett's `tag:/type:/lang:/status:` expressions), notifications, acquisition rules and download routes.
9. **One task/job queue** with the Arr-style Tasks page: Refresh Indexer Definitions, Indexer Health Check, RSS Sync (owned by acquisition), History Cleanup, Backup, Housekeeping.
10. **Exposed compatibility endpoints (migration only, Should).** Per-indexer Torznab at both Prowlarr-style (`/{id}/api`) and Jackett-style (`/api/v2.0/indexers/<id>/results/torznab`) paths, an `all` aggregate plus filter expressions, and the Jackett JSON results API only if the qBittorrent search plugin is kept. All of them use one API key, proxy downloads server-side so tracker credentials never leave Matinee, and add a `tag=internal`-style marker for debrid-cached releases, as debrid-cache-proxy does now.
11. **Secrets and backups.** Tracker passwords, cookies, passkeys and API keys live encrypted in SQLite. They are redacted in logs, history, and the "raw request/response" debug view. Global backups include them and are private (matches the current home-services backup warning).
