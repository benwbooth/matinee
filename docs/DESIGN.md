# Matinee: design

Matinee is a home media app (feature parity checklist: [FEATURES.md](FEATURES.md)) that works **like Stremio**: browse a catalog, press
play, and it streams right away. It can also **cache and pre-download on a
schedule**, so the next episode is already on disk. It has **user accounts**,
**requests**, and a **family mode** in which kids request titles and a parent
approves what they may watch.

It replaces this stack in `~/src/home-services` with one Rust program:

| Today | In Matinee |
|---|---|
| Stremio (+ `stremio-importer`) | Catalog, instant streaming, Stremio add-on client |
| Jellyfin (server, web UI, users) | Library, metadata, accounts, playback, transcoding |
| Seerr | Requests, approvals, family mode |
| Sonarr / Radarr / Sportarr | Monitoring, release choice, import, upgrades |
| Prowlarr / Jackett | Indexer engine (Torznab/Newznab + Cardigann YAML) |
| rdtclient + `debrid-cache-proxy` | Native debrid clients and cached-release ranking |
| media-janitor | Retention and cleanup rules |
| Bazarr (not installed yet) | Subtitle search, download, sync |
| qBittorrent WebUI | Matinee's own torrent pages |
| Homepage tiles, VPN scripts | Status page, VPN health |

**Kept as-is:** the **qBittorrent backend** (Matinee only replaces its
frontend, through the WebUI API) and the **`pia-vpn` container** with its
port-forward updater. Matinee watches both and does not reimplement them.

Clients:

- **Web**: Leptos (WASM), with desktop and mobile layouts, installable as a
  PWA, Web Push notifications.
- **Desktop**: cxx-qt + QML, playback through libmpv, offline downloads.
- **Hearth**: calendar widget for upcoming media, quick add/request.

---

## 1. How it is meant to feel

1. Open Matinee, see **Continue watching**, **Up next**, **Coming this week**,
   and catalog rows (trending, by genre, Stremio add-on catalogs).
2. Click a title and press **Play**. If a copy is already on disk, it plays from
   there. If not, Matinee picks the best stream (cached on debrid first, then
   torrent) and starts within seconds. No "download first" step.
3. Click **Keep** or **Follow**, and Matinee keeps a copy or grabs each new
   episode ahead of time, in the download window you set (for example 1–7 am).
4. A kid sees only titles that were approved for them. Pressing **Request** on
   anything else sends the parent a phone notification with Approve/Deny
   buttons.

### Per-title modes

Every movie, series or sports event has one mode, shown as a segmented
control on its page:

| Mode | Meaning |
|---|---|
| **Stream** (default for browsing) | Nothing is kept. Plays from debrid/torrent each time. |
| **Cache** | Whatever gets streamed is kept on disk until retention removes it. |
| **Follow** | Pre-downloads new episodes or the release ahead of time, during the download window. Upgrades quality when a better copy appears. |
| **Keep** | Like Follow, but retention never deletes it (today's `keep` tag). |

Series also get **"Keep next N ready"**: as someone watches, the next N
episodes are pre-downloaded and watched ones become eligible for cleanup.
Each user's Up next drives this, so one kid's show does not pull a whole series.

### Download schedule

- **Download windows**: times when grabs and qBittorrent run at full speed;
  outside them, alternate speed limits (qBittorrent's own scheduler, set by
  Matinee), or paused.
- **Air-time aware**: Follow grabs each episode as soon as it is out, and the
  window only applies to non-urgent work (upgrades, back catalog).
- **"Ready by"**: "have this movie ready by Friday 7 pm" puts it ahead of the
  window.
- **Disk budget**: a cap or minimum free space per library; the planner never
  queues work that would break it (it uses the janitor's emergency rules).

---

## 2. Accounts and family mode

### Accounts

- Users with a password and optional passkey (WebAuthn), profile avatar, and
  a quick **profile picker** on shared screens (TV/desktop) protected by a
  4–6 digit profile PIN.
- Roles: **Owner** (Ben: everything, including settings), **Adult** (watch
  anything, request, approve only if allowed), **Kid** (family rules apply),
  **Guest** (time-limited link, no requests).
- Per user: watch history, resume points, Up next, favourites, subtitle
  and audio language, default quality, device list with sign-out.
- Import on first run: Jellyfin users and their watched/resume state, Seerr
  users and request history.

### Family mode (kid accounts)

A kid can see and play only:

1. Titles a parent **approved** for that kid (or for "all kids"), and
2. Anything matching an **auto-allow rule** the parent set: maximum rating
   (e.g. TV-Y7 / PG), allowed genres, specific collections, "anything already
   approved for an older sibling".

Everything else is hidden from rows, or shown blurred with a **Request**
button (parent's choice per kid).

**Requests**:

- A kid or adult presses **Request** with an optional note ("for the
  sleepover"). Kids can also request a specific season or "the next season
  when it comes out".
- The parent gets a Web Push notification (and, if set, an ntfy message with
  action buttons, the same way screentime does it) showing poster, rating,
  content advisories (TMDB certifications and keywords; Common Sense–style
  notes when a provider is set) and the note. Buttons: **Approve**,
  **Approve + Follow**, **Deny**, **Approve for 24 h**.
- Approving grants watch permission. It can also start a download (Follow
  or Keep) so the title is ready, which the old Seerr flow always did.
- Adults' requests mean "please download this" and can be auto-approved.
- Quotas per user (requests per week) and an approval inbox in the web UI.

**Other guards for kids**: no free-text search of stream sources (they search
the catalog; stream choice is automatic), no Stremio add-on management, no
settings, a viewing-hours schedule per kid, and an activity page for the
parent (what was watched, when, on which device).

---

## 3. Architecture

```
                         ┌───────────── matinee-server (one process) ─────────────┐
 web (Leptos/WASM) ─┐    │ accounts · family · requests                            │
 desktop (cxx-qt) ──┼──► │ catalog/metadata · library scanner                      │
 hearth widget ─────┤    │ planner (schedule, follow, ready-by, disk budget)       │
 Chromecast ────────┘    │ acquisition (monitor, decide, import, upgrade)          │
                         │ indexers (Torznab/Newznab, Cardigann)                   │
                         │ downloads: debrid clients · qBittorrent API client      │
                         │ streaming: direct play · HLS transcode · torrent stream │
                         │ subtitles · janitor · calendar/iCal · status/VPN health │
                         └────────────┬──────────────────────────┬────────────────┘
                                      │ WebUI API                │ HTTP via vpn-proxy :8888
                              qBittorrent (pia-vpn netns)    indexers, scraping
```

- **One server binary** (Axum + Tokio), SQLite through sqlx, tasks run by
  an internal job queue with retries and history (like the Arr "Tasks" pages).
- **Network**: the server runs on the LAN (not inside the VPN namespace), so
  every client can reach it. All indexer/torrent-site traffic goes through the
  existing `vpn-proxy` (tinyproxy in `pia-vpn`); a request that cannot go
  through it fails instead of leaking. qBittorrent stays in `pia-vpn`. Debrid
  APIs and metadata providers are direct.
- **Paths**: the same `/data` = `/mnt/stuff` mapping as today so imports
  hardlink instead of copy.
- **Access**: `matinee` DuckDNS name pointing at the server's **private**
  LAN address (like `benwbooth-nixos.duckdns.org` → 192.168.1.247), with a
  Let's Encrypt DNS-01 cert from the existing DuckDNS token. Nothing is
  port-forwarded on the router: outside the house it works only through the
  home OpenVPN.
- **Deploy**: Docker image from `nix build .#docker`, added to
  `home-services` and deployed by devloop, like screentime and kog. Uses
  `/dev/dri` for VAAPI on the 7900 XTX.

### Crates

| Crate | Role |
|---|---|
| `matinee-core` | Domain types, release-name parser, quality/format scoring, rule engine (shared by server and clients) |
| `matinee-server` | HTTP API, jobs, all backends |
| `matinee-indexers` | Torznab/Newznab client, Cardigann YAML engine |
| `matinee-debrid` | Premiumize, AllDebrid, Real-Debrid, TorBox |
| `matinee-qbit` | qBittorrent WebUI API client |
| `matinee-stream` | Range serving, HLS segmenter (ffmpeg), torrent-stream reader |
| `matinee-subs` | Subtitle providers, sync (alass-core), conversion |
| `matinee-web` | Leptos UI |
| `matinee-desktop` | cxx-qt + QML app, libmpv |
| `matinee-cli` | `matinee upcoming --watch` (JSON lines for Hearth), admin tools |

The API is plain JSON over HTTPS plus a WebSocket event stream (download
progress, new requests, calendar changes), so every client updates
without polling.

---

## 4. Catalog, metadata and library (replaces Jellyfin's library)

- Metadata: TMDB (movies/TV, certifications, trending, artwork), TVDB as
  fallback for episode ordering, TheSportsDB for sports (what Sportarr's
  plugin did). Artwork cached and resized on the server.
- Stremio add-on client: Matinee speaks the Stremio add-on protocol
  (`manifest.json`, `catalog`, `meta`, `stream`, `subtitles`), so catalogs
  and stream sources from add-ons the user configures appear in it.
  Kid accounts only see add-on catalogs the parent enabled.
- Library scanner: inotify plus a periodic scan of `/mnt/stuff/Media/{TV,
  Movies,Sports}`, matching files with the release parser, ffprobe for
  streams/codecs/HDR/chapters; intro/credits detection later (chromaprint).
- A title exists once in the catalog whether or not a file is on disk; files,
  stream sources and downloads hang off it. That is what makes the
  Stream/Cache/Follow/Keep switch possible.

## 5. Playback and streaming

Order of sources when Play is pressed:

1. **Local file** (already cached/kept).
2. **Debrid cached** release: an HTTPS link from the provider, streamed
   through Matinee (so range requests, subtitles and transcoding behave the
   same).
3. **Torrent stream** through qBittorrent (kept backend): Matinee adds the
   torrent with *sequential download* and *first/last piece priority*,
   sets the other files in the torrent to "do not download", serves the file
   over HTTP from the partial download, and when a range request reaches a
   piece that is not there yet, waits for it (`torrents/pieceStates`). Stream
   starts once the first few MB and the last piece (MP4 index / MKV cues) are
   in. Limitation: the WebUI API has no per-piece priority, so a seek far
   ahead of the sequential front waits until it gets there; the player shows
   the downloaded ranges on the seek bar.
4. **Uncached debrid**: queued, so it says "ready in ~N min" instead of
   playing.

Delivery:

- **Direct play** when the client supports the container/codecs (desktop
  with mpv nearly always does).
- **Remux** (container only) or **transcode to HLS** with ffmpeg and VAAPI
  (HDR tone mapping through Vulkan/libplacebo, never ROCm OpenCL) when
  it does not (browsers with HEVC/DTS/PGS, phones on cellular). Bitrate ladder
  per user/network setting. Image subtitles are burned in only when needed.
- If Cache mode is on, what was streamed stays on disk and goes through import.
- Resume points, "watched" at 90%, Up next, and skip-intro markers sync to
  every client.

## 6. Acquisition (replaces Sonarr, Radarr, Sportarr)

- Monitoring per series/season/episode, movie (digital/physical release
  dates), and sports league/event (UFC Main Card future-only, as configured
  now).
- Release parser and decision engine in `matinee-core`: quality, source,
  codec, HDR, language, group, size per minute, custom formats with scores.
  The current `Any` profile ports over unchanged: resolution first, then
  **Cached on debrid**, then source; 1080p fallback, WEB 2160p preferred,
  10 MB/min minimum for 4K; "Already downloaded" scores as cached, so
  files upgrade but never sidegrade.
- Safety rules from bootstrap: reject executable/archive-wrapped titles
  before grabbing, re-check real file lists after the debrid provider shows
  them.
- Import: rename by template, hardlink from downloads, move subtitles and
  extras, record history; blocklist failed/stalled releases (janitor rules).
- RSS sync, interactive search page (all releases with scores and reasons for
  rejection), manual import.

## 7. Indexers (replaces Prowlarr and Jackett)

- Torznab/Newznab client for any existing feed.
- Cardigann engine that reads the community YAML definitions used by
  Jackett/Prowlarr (logins, search paths, selectors, filters), pinned to a
  definitions version and updated with a button.
- FlareSolverr remains an external helper when a site needs it (an existing
  tool fits; nothing custom).
- Per-indexer health, rate limits, categories, priority; all requests through
  the VPN proxy.
- Matinee can also **expose** a Torznab endpoint so other tools keep working
  during the migration.

## 8. Downloads

- **Debrid** (replaces rdtclient): native clients for Premiumize (in use),
  AllDebrid, Real-Debrid, TorBox. Instant-availability check replaces
  `debrid-cache-proxy` (hash cache in SQLite, link→hash resolution with the
  same 40 s budget). Download from the provider to `Downloads/debrid-*`, then
  delete the cloud copy after import (current behaviour). Provider order:
  Premiumize → AllDebrid → qBittorrent.
- **qBittorrent** (kept backend, new frontend): torrents list with filters,
  per-torrent files/peers/trackers/pieces, categories, speed limits and the
  alternate-speed scheduler, add by magnet/file, RSS off (Matinee does RSS).
  Shows the forwarded PIA port and whether qBittorrent is listening on it.

## 9. Subtitles (replaces Bazarr)

- Providers: OpenSubtitles.com (API key), Podnapisi, Subdl, Addic7ed, plus
  Stremio add-on subtitle sources.
- Matching by file hash first, then release name/group; scores like Bazarr.
- Language profiles per user (kids: English plus forced/SDH preferences).
- Extracts embedded text tracks; converts SRT/ASS/VobSub-OCR (tesseract, as in
  sheaf) to WebVTT for browsers.
- Timing sync with `alass-core` (Rust) against the audio or an embedded
  track; manual offset slider in every player.
- Runs after import, on a schedule for missing ones, and **on demand during
  streaming**: an un-downloaded stream can still get subtitles because the
  release name/hash is known.

## 10. Retention (replaces media-janitor)

Port of `media_stack/janitor.py` rules: per-library enable, min seeding ratio
and age, watched (today: the owner only; see FEATURES.md decisions), require-ended series, keep tag (= **Keep** mode),
emergency free-space floor with allow-unwatched, failed-import and stalled-
download cleanup with grace periods, TBA title refresh. Adds per-mode behaviour
(Cache items expire after N days unwatched; Keep-next-N frees watched
episodes) and a dry-run preview page showing what would be deleted and why.
Deletions go through the sandboxed test setup in tests (never real mounts).

## 11. VPN and system status

- Reads `pia-vpn` state: tunnel up, public IP (via the proxy), region,
  forwarded port, qBittorrent listen port, kill-switch test (a direct request
  from the VPN namespace must fail).
- Region switch and reconnect buttons. The current docker-socket proxy is
  read-only (`POST=0`), so this needs a restart-only path (open decision).
- Checks that qBittorrent is bound to `tun0`: today it isn't, and `pia-vpn`
  has no kill switch, so a dropped tunnel leaks (found 2026-11-28).
- Status page for every subsystem (replaces the Homepage tiles and
  `update-containers.py --check` probes for the parts Matinee owns).

## 12. Calendar and Hearth widget

- **Calendar** of upcoming episodes, movie releases and sports events,
  coloured by state (wanted / downloading / ready / streamable now), filtered
  per user (kids see only approved titles).
- **iCal feed** per user (`/api/calendar.ics?token=…`) so Almanac and phones
  can subscribe.
- **Hearth**:
  - `services/Media.qml` singleton fed by `matinee upcoming --watch`
    (JSON lines, pushed on change; no polling, never blocking the UI thread).
  - Menu bar indicator **Upcoming** (`ipcName: "indicator-matinee"`, entry in
    `BarItems.qml`): the week ahead with posters and air times, today's ready
    items with a Play button (opens the desktop client), the request inbox
    count for parents with Approve/Deny inline.
  - **Add to Matinee…** search field in the popup: type a title, pick a
    result, choose Stream/Follow/Keep (or Request for kid accounts).
  - Optional: Matinee events as a calendar in the clock popup's month grid.
  - Tooltips, a Help entry, a Settings row (server URL, account) per Hearth
    conventions. Packaged in Hearth's `nixosModules` (`nix/apps/matinee.nix`).

## 13. Clients

### Web (Leptos)

- CSR WASM app served by the server (same pattern as screentime: content
  ETags, size-optimized wasm profile).
- **Layout option**: automatic by width, with a manual Desktop/Mobile switch
  per device. Mobile: bottom tab bar (Home, Search, Calendar, Downloads,
  Profile), poster grids, a full-screen player. Desktop: sidebar, wide rows,
  admin pages (indexers, profiles, torrents, logs).
- Player: `<video>` with native HLS on Safari and hls.js elsewhere (small JS
  interop), subtitle picker with offset, quality picker, Cast button.
- PWA install + Web Push for requests, approvals and "ready to watch".

### Desktop (cxx-qt)

- QML UI with the same sections as the web app; libmpv player (direct play
  of everything, HDR passthrough, subtitle sync slider).
- **Offline downloads**: pick titles or "next N episodes" to sync to the
  laptop on a schedule (only on home Wi-Fi / AC power), resume points
  upload when back online.
- Rules from the house conventions: NativeTextRendering + 0.001 px nudge from
  the first commit, no network/disk work on the UI thread (requests return via
  signals), tooltips on everything, Help menu with searchable shortcuts, a
  first-run welcome.

### Chromecast

The family watches on a Chromecast, not TV apps. Phones and tablets can also
use the Jellyfin iOS apps against Matinee's Jellyfin-compatible API (§17).
Casting works from the web app (Cast SDK in Chrome/Android)
and the desktop client (Cast protocol over the LAN, e.g. `rust_cast`):

- The Chromecast loads a Matinee URL with a short-lived signed token, so
  it needs no login. It is on the LAN, so the private-IP DuckDNS name and
  its Let's Encrypt cert work for it.
- Start with Google's Default Media Receiver (HLS/MP4, WebVTT subtitles);
  the server picks direct play, remux or transcode for the Chromecast's
  model (codec list per generation: HEVC/4K only on Ultra/Google TV).
- The sender stays the remote: play/pause/seek, subtitle and audio track,
  and progress written back to the user's resume point. Torrent-stream
  seeks show the same downloaded-range bar.
- Later, a custom receiver (needs a Cast developer registration) for a
  Matinee-styled screen with Up next and skip intro.

---

## 14. Migration from the current stack

Matinee runs **beside** the existing containers until each part is proven:

1. **Import** (read-only): Sonarr/Radarr/Sportarr series, movies, profiles,
   history; Jellyfin users, watch state, libraries; Seerr requests; Prowlarr/
   Jackett indexers; rdtclient/Premiumize settings; Stremio library (from
   `stremio-importer`'s logic).
2. **Shadow mode**: Matinee computes what it *would* grab or delete and shows
   the differences from the Arr apps and janitor.
3. **Cut over per subsystem**, stopping the old container each time:
   torrent UI → indexers → acquisition → requests → subtitles → janitor →
   playback (last, once web, desktop and Chromecast cover every screen).

## 15. Build order

The phase plan moved to [FEATURES.md](FEATURES.md#revised-phases) after the
feature-parity audit of every replaced app (2026-11-28). Each phase ends with
its Must features matched and the old app switched off.

## 16. Testing

- Unit tests for the release parser and scoring against the Arr apps'
  published test vectors.
- Fake indexer, fake debrid provider and a qBittorrent in a throwaway
  container on a test network for integration tests; no real indexers or
  downloads in CI.
- Retention/import tests run on loop-mounted scratch images only, never
  `/mnt/stuff`.
- Web UI checked in the browser pane at desktop and mobile sizes; desktop
  client screenshots on a private Xvfb.

## 17. Decided

- No TV apps; the family uses a **Chromecast** (§13).
- **Jellyfin-compatible API** (Ben, 2026-11-30, reversing the earlier "no"):
  Matinee answers the Jellyfin REST API well enough that the Jellyfin iOS
  apps (Jellyfin Mobile, Swiftfin, and Infuse's Jellyfin mode) sign in and
  browse, play, resume and mark watched, with Matinee's accounts, family
  rules and playback decisions behind it.
- **Usenet**: maybe later, low priority; debrid is the main source.
- **Remote access**: DuckDNS name to a private IP, home VPN required.
- **screentime**: stays a separate app; no account link.
- Repo: public, github.com/benwbooth/matinee.
