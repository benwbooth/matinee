# Matinee feature parity

Matinee replaces Jellyfin, Seerr, Sonarr, Radarr, Sportarr, Prowlarr,
Jackett, rdtclient, the qBittorrent web UI, Stremio, Bazarr and the
home-services glue scripts. Before any of them is turned off, Matinee has to
do everything this household uses them for, as **one** app: one catalog, one
set of rules, and one of each supporting system instead of eleven copies.

The full inventories (about 3,600 rows, audited 2026-11-28 from each app's
docs and source) are in [`features/`](features/). Every row is rated:

- **Must**: needed before the old app can be switched off.
- **Should**: worth having soon after.
- **Later**: nice to have.
- **Skip**: not needed here, with the reason.

| Inventory | Must | Should | Later | Skip |
|---|---:|---:|---:|---:|
| [Jellyfin + Jellyfin Web + desktop player + plugins](features/jellyfin.md) | 146 | 87 | 40 | 46 |
| [Seerr](features/seerr.md) | 126 | 57 | 19 | 37 |
| [Sonarr + Sportarr](features/sonarr-sportarr.md) | 190 | 122 | 48 | 39 |
| [Radarr](features/radarr.md) | 130 | 74 | 36 | 21 |
| [Prowlarr + Jackett](features/prowlarr-jackett.md) | 109 | 43 | 12 | 19 |
| [qBittorrent web UI + rdtclient](features/qbittorrent-rdtclient.md) | 83 | 77 | 51 | 53 |
| [Stremio + Bazarr](features/stremio-bazarr.md) | 165 | 67 | 20 | 39 |
| [home-services glue (janitor, cache proxy, bootstrap, VPN, updater)](features/home-services-glue.md) | 167 | 43 | 5 | 18 |

Counts are ratings in each file. A row rated "Must here, Later there" is
counted under both. Many Musts appear in several inventories (Radarr's and
Sonarr's queues, for example); in Matinee they are built once, as described
below.

When a phase is done, its Musts are ticked off in the inventories (change
`**Must**` to `**Must** ✅`), so the files stay the checklist.

---

## One of each: how the apps merge

Each line is one Matinee subsystem and the features it absorbs.

1. **Catalog: one title, many IDs.** A movie, series, episode or sports event
   exists once, keyed by TMDB/TVDB/IMDb/sportarr.net IDs. It covers Jellyfin's
   library, Sonarr/Radarr/Sportarr's series and movies, Seerr's TMDB browsing
   and Stremio's catalogs. Files, streams, requests, monitoring, subtitles,
   trickplay and skip segments all attach to that record. Jellyfin's "missing
   episodes" view is simply the catalog's normal state. The glue that only
   kept those apps in sync goes away: Arr→Jellyfin refresh, the Seerr library
   sync, the TVDB mismatch fixer, the janitor's identity repair and the
   Stremio importer.
2. **Metadata: one fetcher and one artwork cache.** It serves both browsing
   and the library. It keeps today's on-disk naming (including Sportarr's
   `{League}/Season {Year}/… S{Year}E{N} … ptN` and `{sportarr-ev-ID}`), XEM
   scene numbering, and absolute and daily numbering, so the existing library
   imports without renaming anything.
3. **Accounts, permissions and family rules.** The Jellyfin user policy
   (maximum rating, block unrated, allowed/blocked tags, access schedule),
   Seerr's permission flags and quotas, and Matinee roles merge into one
   model. **One rule language** (rating, genre, keyword, collection, tag,
   language, year) drives four things:
   - kid auto-allow rules,
   - the household blocklist,
   - discover filters,
   - Seerr-style override rules (who or what goes to which profile or folder).

   It is evaluated live, not as a weekly job. The kid filter applies on
   *every* path: search, home rows, Up next, calendar, collections, people
   pages, Stremio catalogs, cast URLs and iCal.
4. **Requests: one engine, two grants.** A request results in a *watch
   grant* (what a kid may see) plus an *acquisition mode*
   (Stream/Cache/Follow/Keep). The engine keeps Seerr's status vocabulary so
   its history imports 1:1. It adds what Seerr lacks: a request note, a
   decline reason, and Approve-for-24-h. Seerr issues become actions: a
   bad-video issue blocklists the release and grabs another, and a subtitle
   issue re-searches or re-syncs the subtitles.
5. **Decision engine: parsing, quality profiles and custom formats.** It is
   shared by TV, movies and sports, by downloads, **and by stream picking**
   (Stremio add-on streams go through the same parser).
   - "Cached on debrid" and "already on disk" are native conditions.
   - Release-safety rejects (executables, archives, the real file list) are
   hard rejects in the same engine.
   - It imports TRaSH custom-format JSON directly.
   - The current `Any` profile ports exactly: resolution 4M/3M/2M/1M, cached
     +100k, source scores, low-grade −5M, executable −100M, cutoff at cached
     WEB 2160p, and a 10 MB/min floor for 4K.
   - It adds Radarr's minimum-availability model (announced / in cinemas /
     released plus delay) and delay profiles.
6. **Indexers: one engine.** It runs Cardigann YAML from a pinned
   Prowlarr/Indexers release, with Jackett-dialect YAML for sites only
   Jackett has, plus Torznab/Newznab.
   - There is no "app sync": RSS/search toggles, priority, seed goals and
     minimum seeders sit on the indexer record itself.
   - Queries go only to indexers that support the category.
   - All indexer traffic goes through vpn-proxy and stops if the proxy is
     down. FlareSolverr is used only when Cloudflare is detected.
   - Private-tracker releases go only to qBittorrent, never to debrid.
7. **Downloads: one model.** A qBittorrent torrent and a debrid transfer
   (provider stage, then local download, then unpack) are the same
   `Download`, with one status, one list and one set of filters. Categories
   and tags belong to Matinee and are copied to qBittorrent. A pasted magnet
   or the browser's magnet handler goes through the decision engine (cached?
   then debrid, else qBittorrent).
8. **Queue hygiene: one rule table.** It covers today's janitor states for
   every source, sports included:
   - dangerous file, or no video at all: act immediately,
   - failed import: 15-minute grace,
   - stalled: 10-minute grace,
   - title still TBA: hold,
   - download mount looks broken: never act.

   Each case blocklists the release and runs one deduplicated re-search.
   rdtclient's retries and lifetimes, qBittorrent's stalled/errored states
   and the Arr blocklists all feed this one blocklist.
9. **Retention and trash: one place that deletes.** It covers:
   - janitor retention (watched, 14-day file and torrent age, ratio 2.0 for
     real torrents, linked import history, not streaming, category match),
   - emergency cleanup (10% free floor, TV and sports only, oldest watched
     first, re-measure after each delete, movies never),
   - the Radarr/Sonarr recycle bin and upgrade replacements,
   - Sportarr's per-league "delete after N days",
   - removing debrid cloud copies 60 minutes after import.

   qBittorrent's share-limit action is set to Stop and rdtclient-style
   auto-deletes are off: only Matinee removes torrents or files. It fails
   closed: missing data blocks a deletion, packs are kept while any episode
   depends on them, and shared paths are kept. The disk-budget planner uses
   the same rules, so nothing is queued that would break the free-space
   floor.
10. **Playback: one engine** for local files, debrid HTTPS and partial
    torrent files.
    - It chooses between direct play, remux, audio-only transcode and VAAPI
      transcode on the 7900 XTX.
    - HDR tone mapping uses Vulkan/libplacebo, never ROCm OpenCL, which hung
      this GPU.
    - Each client has its own codec profile (browsers, mpv desktop, each
      Chromecast generation), and the reason for any transcode is always
      shown.
    - Resume, watched at 90%, Up next with autoplay, and binge groups (prefer
      the same release group or quality as the last episode).
    - Trickplay thumbnails, chapters, and intro/credits/recap segments
      (chapter names, then chromaprint, then black frames) with per-user
      auto-skip.
    - The desktop client keeps Ben's Auto Crop (mpv cropdetect), MPRIS, and
      screensaver inhibit.
11. **Subtitles: one pipeline** for files on disk *and* streams. It uses
    Bazarr's providers and scoring (episode hash 359, movie hash 179, minimum
    scores, upgrades) and Stremio subtitle add-ons as one more provider.
    - Language profiles include hearing-impaired (HI), forced, and
      audio-language exclusions.
    - It syncs automatically below a score threshold, and the player's
      offset can be saved to the file.
    - Image subtitles are handled per client: mpv plays them, while the
      browser and Chromecast get OCR or burn-in.
12. **Stremio add-ons.** It speaks the full protocol: config carried in the
    add-on URL, `idPrefixes`, extra (search/genre/skip), and the stream hints
    `bingeGroup`, `notWebReady`, `proxyHeaders`, `videoHash`. Add-ons are
    owner-only, ordered, and the parent picks which catalogs each kid sees.
13. **Events and notifications.** Internal events (imported, deleted,
    metadata changed) replace app-to-app connections. User notifications are
    one system: Web Push and ntfy with action buttons first, then webhook
    and others. It carries every Seerr event type, Arr's grab, import,
    upgrade and health events, janitor actions, VPN, debrid and subtitle
    events. Each user picks which events reach which channel; posters are
    embedded, and a user isn't notified about their own actions.
14. **One history and activity log.** Jellyfin activity and playback stats,
    Arr history, Prowlarr query stats, Seerr request log, janitor actions and
    Bazarr history all go into one queryable event table, with per-user
    filters and one retention setting.
15. **One tag system** across titles, indexers, profiles, download routes,
    notifications, retention and subtitle profiles. The janitor's `keep` tag
    becomes Keep mode.
16. **One scheduler** with an Arr-style Tasks page (run now, cancel). Heavy
    media jobs (trickplay, chromaprint, ffprobe sweeps, backlog search) obey
    the download window and pause while the GPU is transcoding.
17. **Health and status in one place.** It covers every Arr health check;
    indexer backoff (VPN-down failures don't count against an indexer);
    qBittorrent bound to the VPN with its listen port matching the forwarded
    port; debrid key, expiry and rate limits; disk and mount checks; and
    retention-pass freshness. A machine-readable endpoint lets
    `update-containers.py --check` call it. It keeps the updater's rule:
    warnings that were already there are tolerated, new ones are flagged.
18. **One calendar and iCal feed**: episodes, movie releases (cinema,
    digital, physical) and sports events with "Live now", filtered per user.
    It also feeds the Hearth widget.
19. **System.** One settings store replaces the janitor and bootstrap
    environment variables, with explanations and the same bounds; updates
    never overwrite user settings. Also one backup (scheduled, restorable,
    private because it holds secrets), one log viewer with secrets removed,
    and one OpenAPI-documented API.

### What gets dropped

- **Jellyfin:** Live TV/DVR, music, DLNA, the plugin framework, a
  Jellyfin-compatible API and built-in TLS.
- **Seerr:** media-server, Plex and Tautulli connections; *arr connection
  settings; Helm/Terraform.
- **Indexers and download clients:** Prowlarr app sync, rdtclient's
  qBittorrent/SABnzbd emulation, qBittorrent's own RSS, search plugins and
  torrent creator.
- **Glue between apps:** Homepage secret files, Jellyfin plugin ABI pinning,
  the Jackett→Prowlarr mirror, and the qBittorrent Jackett search plugin
  (Matinee's search page replaces it).
- **Usenet:** stays Later, but the download model doesn't assume torrents.

---

## Ben's rules for acquisition and streaming (2026-11-30)

- **Match Sonarr, Radarr, Sportarr and Stremio** in everything they do well.
- **No stuck queue, ever.** The *arr queue that fills with "import blocked",
  "stalled", "no files found" and waits for a person does not exist in Matinee.
  Anything that stalls, fails, can't be imported, turns out fake or dangerous,
  or misses its deadline is blocklisted and the next best release is grabbed
  automatically (same for streams: the next best stream starts). A person is
  only told when there are no candidates left, and even then Matinee keeps
  searching on its schedule. There is no "manual import needed" state.

- **Black-bar trimming (Auto crop) in every player**, the same as Ben's
  Jellyfin Desktop patch (`home-services/jellyfin-desktop-autocrop`):
  mpv `cropdetect=limit=16/255:round=2:reset=0` for about 350 ms, up to three
  tries if no metadata yet, reject any crop keeping less than half of either
  dimension, apply `video-crop`, remove the filter right away; picking another
  aspect ratio removes the crop. In Matinee: the desktop client (mpv) does
  exactly this; the web player samples frames into a canvas with the same
  threshold and trims with CSS (no transcoding); for the Chromecast the server
  crops while transcoding (ffmpeg `cropdetect` + `crop`). A per-title "always
  auto crop" option remembers it. Web player done (phase 4a): it also
  ignores one-sided "bars" (top and bottom, or left and right, differing by
  more than 1%), which are dark picture rather than letterboxing.
- **Stream like Stremio, without add-ons** (Ben, 2026-11-30): no Torrentio
  or add-on layer. Matinee searches the same indexers Sonarr/Radarr/Sportarr
  use and offers each release as **Stream now** (Premiumize-cached → its link
  straight into the player; otherwise qBittorrent in sequential order) or
  **Download**. The indexers are Matinee's own: a native Cardigann engine
  running Prowlarr's definition files (kept up to date from Prowlarr's
  Indexers repo), with the indexer list imported from Jackett/Prowlarr.
  This pulls phase 6's indexer core into phase 4b.
  Torrent streaming (done 2026-11-30) goes through qBittorrent: sequential +
  first/last pieces, force-started past the queue, only the chosen file,
  reads gated on qBittorrent's piece map. Limits of using qBittorrent as the
  engine (its API has no per-piece deadlines): a healthy torrent takes about
  a minute to start, and seeking past what's downloaded waits. The torrent
  keeps downloading afterwards in the "Matinee streams" category.
- **No Jellyfin-compatible API** (Ben, 2026-11-30): built and tried at
  /jellyfin for the Jellyfin iOS apps, then removed by Ben's decision. The
  phone experience is Matinee's own web app (see the phone rule above).
- **A great phone experience in the web app itself** (Ben, 2026-11-30), not
  only through the Jellyfin apps: every screen designed for the phone layout
  too (player with touch controls: tap to show/hide, double-tap sides to skip,
  big targets, safe areas, rotation; title pages and the sources list stacked
  for phones with a bottom sheet for Stream now / Download), and checked at
  phone size before a phase counts as done.
- **Import from Stremio**: its library becomes Favorites, its watch progress
  carries over, titles not yet in the library are added (phase 3). Its add-ons
  come across in phase 4.

## Corrections to the design found by the audit

- **VPN leak (found 2026-11-28, fixed 2026-11-30).** `pia-vpn` had no
  firewall and a default route via eth0, qBittorrent wasn't bound to an
  interface, and DNS went to the host's resolver. Now: qBittorrent is bound to
  `tun0`, `pia-vpn` has an iptables kill switch (only tun0, the LAN, the VPN
  server being connected to and PIA's sign-in API leave the namespace), and
  DNS goes to PIA's resolver through the tunnel. The maintenance check
  enforces all of it, and Matinee's health page should show it.
  Recreating `pia-vpn` strands the services sharing its network until they
  are recreated too; Matinee's VPN controls must do both.
- **Restarting pia-vpn.** The docker-socket proxy is read-only (`POST=0`),
  so Matinee's "reconnect / change region" button needs a separate,
  restart-only path.
- **Jackett runs outside the VPN** today, unlike Prowlarr and qBittorrent.
  Matinee sends all indexer traffic through vpn-proxy, which is stricter.
- **"Watched" for retention** today means the Jellyfin admin user only, not
  "watched by everyone" as DESIGN §10 said. To decide: owner, everyone, or
  whoever follows the title. The preview page shows which user is blocking
  a deletion.
- **Real-Debrid** dropped instant availability in late 2024, so "cached?"
  works only with Premiumize (and TorBox, and AllDebrid if it still works).
- **qBittorrent's sequential and first/last-piece endpoints only toggle.**
  Read the state first, and gate newer endpoints on `app/webapiVersion`.
- **Today's janitor doesn't handle sports downloads in its failed/stalled
  rules.** Matinee's queue rules apply to all three kinds.

---

## Revised phases

Each phase ends with its Musts working, the old app's feature rows ticked,
and (from phase 2 on) a shadow comparison against the running old app before
it is stopped.

| Phase | Builds | Switch off |
|---|---|---|
| 0 ✅ | Accounts, sessions, profile picker with PINs, web shell (desktop/mobile), Docker deploy | — |
| 1 ✅ | Foundations: event bus, scheduler + Tasks page, settings store, tags, history log, health/status page (VPN, mount, disk), backups, logs, access tokens | Homepage media tiles (status part; the queue/now-playing tiles wait for their phases) |
| 2 ✅ | Downloads: the full qBittorrent web UI rebuilt (every column, action, dialog, Options key, RSS, search, statistics, log, creator, cookies), native Premiumize (AllDebrid/TorBox later), one Downloads list, download windows, free-space guard, magnet handler | qBittorrent WebUI use now; rdtclient once Sonarr/Radarr move to Matinee (phase 7) |
| 3 ✅ | Catalog + library import (Sonarr, Radarr, Sportarr, Jellyfin cast/collections/watch state, Stremio library/progress), drive scanner, artwork cache, library pages | — (TMDB browsing needs a free API key) |
| 4 | Playback: direct play/remux/VAAPI, per-client profiles, resume/Up next, trickplay, segments + skip, Chromecast, web player; Stremio add-on client; instant streaming (local, debrid, torrent stream) | Stremio |
| 5 | (5a done 2026-11-30: rules, requests, approvals with push/ntfy, quotas, hours, activity. 5b done 2026-11-30: Discover (TMDB or Cinemeta) with request status badges, watchlist, blocklist, problem reports with replies, Seerr-style request limits, notification event choices and devices, Radarr/Sonarr request options, failed-request retries, Seerr import, phone More sheet) Family + requests: rule language, kid filtering on every path, request engine, approvals with Web Push/ntfy buttons, quotas, issues | Seerr; Jellyfin for watching (with phase 4) |
| 6 | (done 2026-12-01: Torznab feeds per indexer with Premiumize-cached marking and signed download proxy, Cardigann sign-in with kept sessions, requestDelay pacing, query/grab limits, 30-min result cache, category routing, RSS/automatic/by-hand switches, seeding goals, tags, health + 6-hour alerts, stats, query history, Search page with grab, Sonarr/Radarr/Sportarr switch-over and back. 6b same day: FlareSolverr through the VPN, credentials encrypted at rest, anime absolute-number searches, per-indexer request logging, notification-failure health, Downloads › Search on Matinee's indexers; Prowlarr, Jackett and debrid-cache-proxy retired) Indexers: Cardigann/Torznab engine, vpn-proxy routing, health/backoff, stats, one search page | Prowlarr, Jackett |
| 7 | (7a done 2026-12-01: decision engine with every Sonarr/Radarr quality, custom formats incl. native cached/on-disk, release rules, size limits per minute, today's Any profiles ported exactly (282/282 live releases score the same), TRaSH JSON import, Quality tab with Try a release; Skyhook/Radarr metadata client. 7b done 2026-12-01: Wanted (missing / below cutoff, matching Sonarr's counts), release-to-title matcher (aliases, packs, multi-episode, absolute, daily), RSS check + steady search, Sonarr's pack rules and best-first batches, shadow log compared with the apps' grab history, grab path ready for cutover. 7c done 2026-12-01: naming engine from Sonarr/Radarr's formats (658/669 library files named identically; the rest predate title changes), importer (videos only, samples out, files matched to episodes, upgrade check, hardlink/copy into the title's folder, old file replaced; programs and archives refused, dead mounts never blamed), Matinee's own queue with the janitor's rules built in (stalled 10 min, import failures 15 min, TBA titles wait), blocklist + immediate re-search, Downloads › Queue. 7d done 2026-12-01: sports like Sportarr: events with Sportarr ids, event types and card parts read from Sportarr; UFC matcher (number, Fight Night, on ESPN, date, fighters, DWCS week) and part detection; Sportarr's profile and naming (pt3, {sportarr-ev-…}); Wanted matches Sportarr's 12 missing + 9 cutoff exactly; part-aware import. 7e built 2026-12-01: Matinee adds movies itself (requests go straight to Matinee in matinee mode, TMDB/Radarr metadata refresh every 6 h), title page Downloading panel (monitored, profile, counts-as-out, search now), `matinee-server acquire takeover-radarr` (needs an empty Radarr queue; imports blocklist + history, converts titles, flips movie mode, clears the Radarr URL); home-services RADARR_RETIRED skips Radarr in bootstrap and the janitor. Flipped 2026-12-01: 82 movies, 2 blocklisted releases, 57 history entries taken over; Radarr stopped (compose profile retired). 7f done 2026-12-01: Matinee adds and looks after shows itself (episodes from Skyhook twice a day: new episodes and seasons, renumbering, dropped episodes removed unless they have a file; season and new-season monitoring; show kind), request search straight from the metadata services once an app is retired, `acquire takeover-sonarr`; flipped the same day: 159 shows, 359 blocklisted releases, 500 history entries, episodes and files matching Sonarr's counts; Sonarr stopped. 7g done 2026-12-01: events from sportarr.net like Sportarr (no key needed, same event ids as file names), ESPN fills gaps and stands in when sportarr.net is down (ESPN-only events adopt sportarr.net's id within a day), new events numbered and monitored by Sportarr's Future rule, card-part and event-type tick boxes on the league page, `acquire takeover-sportarr`; flipped the same day: 1 league, 845 events, 1 blocklisted release, 23 history entries; Sportarr stopped, Jellyfin's Sportarr plugin points at sportarr.net. All three download apps are retired. Open: adding a new league from the UI (only takeover + refresh today)) Acquisition: decision engine + `Any` profile, monitoring/modes (Stream/Cache/Follow/Keep, keep next N), RSS, import (packs, hardlinks, naming), queue hygiene, upgrades, sports parts | Sonarr, Radarr, Sportarr |
| 8 | (8 done 2026-12-01, live (deleting for real) the same day with the janitor's retention and low-space clean-up switched off: System › Clean-up with the janitor's rules exactly (watched by the Jellyfin admin user or the owner in Matinee, 14-day file and download age, ratio 2.0 for qBittorrent only, category guard, Keep, playing now in Jellyfin or Matinee, require-ended), unmonitor before delete (sports: only that card part), download removed only once no file needs it, shared data kept, low-space clean-up (10% floor, TV and sports only, watched first then oldest, re-measured after each delete, movies never), sports "delete after N days", recycle bin with put back (upgrades too), "why isn't this deleted" for every file, fails closed (drive, Jellyfin, qBittorrent), health check, free-space floor for new downloads, every rule a setting; old apps' import history, Sportarr grabs, RDTClient folders and keep tags read from their databases (677/677 files linked, 9 titles kept). RDTClient and the media janitor retired the same day (their old downloads' folders stay known to the clean-up). Open: the janitor's debrid cloud clean-up is moot (RDTClient idle, all provider copies already gone); qBittorrent orphans left by upgrades stay seeding) Retention + disk planner (janitor rules exactly, fail-closed), recycle bin | media-janitor, debrid-cache-proxy |
| 9 | (9a/9b built 2026-12-01: subtitles for files like Bazarr: language profile (HI either/required/never, forced off/also/only, embedded text/any/none, skip the audio language, untagged-track language), drive index of sidecars, OpenSubtitles add-on (no account) plus optional OpenSubtitles.com, Bazarr's scores and minimums (episodes 90%, movies 70%), adaptive search (every pass, then daily, then weekly), upgrades for 7 days, tidy-ups (ads, spaces, backwards times; sound tags optional), sync below 96%/86%: alass to an embedded text track or the speech, checked against the words spoken (whisper.cpp on Vulkan + duet's phrase-index word matcher; the words win where they disagree by over 1.5 s), lines snapped onto the voice; Whisper writes subtitles when none are found (replaced when real ones turn up), search straight after import, title-page panel with manual pick by score, sync, shift, clean, extract, view, delete and blacklist, Wanted › Subtitles, saved subtitles in the player with a timing control and Save to file. Calendar: episodes, movie cinema/digital/disc dates and sports with Live now, per-person filtering, list and month views, private iCal and JSON feeds. Open: the Hearth widget itself (in the hearth repo), Podnapisi and other regional providers, translation) Subtitles (Bazarr parity, streams too), calendar + iCal + Hearth widget | — (Bazarr was never installed) |
| 10 | (10a started 2026-12-02: `crates/desktop`, Rust + cxx-qt + QML with grove's libmpv render-API player and sheaf's window kit. Sign-in to any Matinee server with the session in the keyring (oo7), Home rows, Movies/Shows/Sports grids with sort and On the Drive Only, search, title pages with seasons and episodes, direct play of every file with resume written back (`PlayInfo.resume`), saved subtitles as tracks, audio/subtitle menus, Auto Crop (cropdetect as in Ben's Jellyfin patch; the picture is framed without its bars, since mpv's video-crop blanks the render API), Up Next, idle inhibit, signed-in artwork with a disk cache, global menu, Help, welcome tour. Open: MPRIS, offline downloads, Calendar and Discover views, requests, profile switching with PIN, Chromecast sender, packaging into /etc/nixos) Desktop client (mpv, Auto Crop, offline sync), transcoding ladder polish, Should items | Jellyfin container |

Phases 3 and 4 come before requests because the household watches daily:
playback parity with Jellyfin and Stremio is the first thing everyone uses.

## Decisions needed

1. Which user's "watched" counts for retention: the owner, everyone, or the
   title's followers? For now (phase 8a): the janitor's rule, the Jellyfin
   admin user (setting "Whose watching counts"), plus the owner's own watching
   in Matinee.
2. How should Matinee restart pia-vpn: a second docker-socket proxy that may
   only restart that container, or a small host helper?
3. ~~4K as a separate quality tier per title, or just one profile?~~
   Decided 2026-12-01: one profile (today's `Any`: one file per title, cached
   WEB 2160p is the goal). Also decided for phase 7: Matinee first runs in
   shadow (decides what it would grab while the apps keep working), then takes
   over one app at a time (Radarr first); metadata comes from the same public
   services Sonarr and Radarr use (Skyhook/TVDB, Radarr's TMDB proxy).
