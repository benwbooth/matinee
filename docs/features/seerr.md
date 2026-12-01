# Seerr

Seerr (v3.x, first release 3.0.0 on 2026-02-14, latest seen 3.5.2 on 2026-11-12) is the merged successor of Overseerr and Jellyseerr. It is a Next.js/Node request manager. Users browse a TMDB-backed catalog, see what the media server (Jellyfin, Emby or Plex) already has, and request movies or TV seasons, optionally in 4K. Requests go through a permission and approval system with quotas. Approved requests are sent to Sonarr/Radarr, and Seerr tracks status through to "Available". It also has issue reporting, a watchlist, a blocklist, ten notification agents, override rules that pick *arr settings per request, and per-user settings. It does not play media.

Sources: docs.seerr.dev (Settings, Users, Notifications, Backups, Extending), GitHub releases v3.1.0 to v3.5.2, and the seerr-team/seerr `develop` source (commit dated 2026-11-27), mainly `server/lib/permissions.ts`, `server/lib/settings/index.ts`, `server/job/schedule.ts`, `server/entity/*`, `seerr-api.yml` and `src/components/*`. Feature names below are the UI labels from the source.

Relevance key: **Must** = core to replacing Seerr for this household; **Should**; **Later**; **Skip** (with a reason).

---

## Discover (home page rows)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Configurable Discover sliders | The home page is an ordered list of rows. An admin can enable, disable, reorder, edit, delete or reset to defaults (Settings > Discover, `/settings/discover`, `add`, `reset`). | **Must** ✅. Merge with Stremio add-on catalog rows and Jellyfin home rows into one row engine. |
| Built-in row: Recently Added | Recently added items from the media-server library (needs the "View Recently Added" permission). | **Must** ✅. Merge with Jellyfin "Latest". |
| Built-in row: Recent Requests | The latest requests with status cards (needs View Requests to see other people's). | **Must** for parents, shown in the approval inbox. |
| Built-in row: Your Watchlist | The user's watchlist (Plex watchlist, or Seerr's local watchlist for Jellyfin users). | **Must** ✅. Merge with favourites / Follow. |
| Built-in row: Trending | TMDB trending (all/movie/tv, time window day/week). v3.2 added trending filter options. | **Must** ✅ |
| Built-in rows: Popular Movies, Popular Series | TMDB popular. | **Must** ✅ |
| Built-in rows: Upcoming Movies, Upcoming Series | TMDB upcoming. | **Must** ✅. Merge with calendar "Coming this week". |
| Built-in rows: Movie Genres, Series Genres | Genre tiles linking to genre browse pages. | **Should** |
| Built-in rows: Studios, Networks | Studio and network logo tiles linking to browse pages. | **Should** |
| Custom row: TMDB Movie/Series Keyword | A row from one or more TMDB keyword IDs. | **Should**. Useful for kid-safe themed rows. |
| Custom row: TMDB Movie/Series Genre | A row from a genre ID. | **Should** |
| Custom row: TMDB Search | A row from a search query. | **Later** |
| Custom row: TMDB Studio / TMDB Network | A row for one studio or network (e.g. Pixar, Disney Channel). | **Should** |
| Custom row: TMDB Movie/TV Streaming Services | A row of titles on given streaming providers in a region. | **Later** |
| Row title and enable toggle | Custom rows have a title, built-in rows can be toggled. | **Must** ✅ |
| Per-user row layout | Not present. Rows are global, set by the admin. | **Should**. Matinee should allow per-profile rows, at least per kid. |
| Hide Available Media | Hides already-available titles from Discover and related rows (search still shows them). | **Skip**. Streaming makes everything "available". |
| Hide Requested Media (v3.5) | Hides requested but not yet available titles from Discover. | **Later** |
| Hide Blocklisted Items | Hides blocklisted titles from Discover for admins too. | **Should**. Merge with family-mode hidden/blurred handling. |
| Discover Region / Discover Language | Filters Discover by regional availability and original language. Global default with a per-user override. | **Should** |
| "View all" browse pages | Full grid pages per row type: `/discover/movies`, `/discover/tv`, genre, keyword, language, studio, network, upcoming, trending, watchlist. | **Must** ✅ |
| Filter slide-over (browse pages) | Release date / first air date range, Studio, Genres, Keywords, **Exclude Keywords**, Original Language, Runtime range, TMDB User Score range, TMDB Vote Count range, Streaming Services, Status (TV), **Content Rating** (certification, exact or range mode). "Clear active filters". | **Must** for content rating, genre and keyword (family rules reuse them). **Should** for the rest. |
| Sort options on browse pages | TMDB discover sorts (popularity, release date, rating, title, asc/desc). | **Should** |
| Infinite scroll / paging | Pages load as the user scrolls. | **Must** ✅ |
| Title card status badges | Badges on posters for Available, Partially Available, Requested/Pending, Processing (with download %), Blocklisted, 4K status. | **Must** ✅. Merge with Matinee per-title modes (Stream/Cache/Follow/Keep) and download state. |
| Quick request from card | Hovering or tapping a card shows a Request button that opens the request modal without leaving the page. | **Must** ✅ |
| Graceful "already available" handling in Discover (v3.2) | Error handling when content is already available. | **Should** |

## Search

| Feature | What it does | Matinee relevance |
|---|---|---|
| Multi search | One box searching TMDB movies, series, people and collections, with infinite results. | **Must**. Merge with Jellyfin library search and Stremio catalog search into one search. |
| ID search prefixes | `tmdb:123`, `imdb:tt…` / `imdb:nm…`, `tvdb:123` jump straight to the item (`server/lib/search.ts`). | **Should**. Cheap to add, great for the owner. |
| Keyword search / company search | `/search/keyword` and `/search/company` back the filter pickers. | **Should** (filter pickers and family rules) |
| Search shows available items | Search still shows hidden-available and hidden-requested items. | **Must** ✅. For kids, search should go through the family filter instead. |
| Kid search restrictions | Not present. Seerr has no age filtering of search. | **Must** ✅ (Matinee family mode: catalog-only search, filtered) |

## Media detail pages (movie, series, collection, person)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Movie page | Backdrop, poster, title, year, runtime, certification, genres, overview, tagline, original title and language, status, budget, revenue, studios, Theatrical/Digital/Physical release dates, keywords, cast row, "View Full Crew". | **Must** ✅. Merge with Jellyfin item page. |
| Series page | First/next air date, series type (incl. Anime badge), networks, episode runtime, seasons list with per-season status (and 4K status), episode count, expandable episode lists with air dates. | **Must** ✅ |
| Ratings | TMDB user score, Rotten Tomatoes Tomatometer and Audience Score, IMDb user score with vote count (`/movie/{id}/ratingscombined`). | **Should** |
| Watch Trailer | Opens the trailer. A "YouTube URL" setting lets you use an alternative frontend (e.g. Invidious). | **Should** |
| Currently Streaming On | Streaming providers in the user's Streaming Region (TMDB/JustWatch). | **Later** |
| Recommendations / Similar | Rows and full pages. | **Must** (feeds "more like this") |
| Cast / Crew pages | Full credit lists, person cards. | **Should** |
| Person page | Bio, combined credits (v3.3 filters out "Thanks" credits), TMDB and IMDb links (v3.2). | **Should** |
| Collection page | Movies in a TMDB collection with status, plus a **request the whole collection** action (movies not yet available). | **Must** for collection requests. Should for the page itself. |
| External links | TMDB, IMDb, Rotten Tomatoes, TVDB, Trakt, Letterboxd, Simkl (v3.4), plus links to the media server, Radarr/Sonarr and Tautulli. | **Should** (TMDB/IMDb/Trakt). Skip the *arr links (internal now). |
| "Play on Jellyfin/Emby/Plex" (and Play 4K) | Deep link to the media server's player. | **Must** ✅ as Matinee's own Play button (Stream/Cache). |
| Download Status block | Live Sonarr/Radarr queue items with progress, ETA and status (from the Download Sync job). | **Must**. Merge with Matinee's download/torrent state. |
| Report an Issue button | Opens the issue modal (needs Report Issues). | **Must** ✅ |
| Add To / Remove From Watchlist | Local watchlist toggle on detail pages. | **Must** ✅. Merge with Follow/favourites. |
| Manage slide-over (admins) | Lists open issues and all requests for the item. Media / 4K Media sections: "Open in Radarr/Sonarr", "Remove from Radarr/Sonarr" (deletes the file, `/media/{id}/file`), "Mark as Available", "Mark as Available in 4K", "Mark All Seasons as Available". Advanced: "Clear Data". "Played By" / play counts (past N days, all time) via Tautulli. | **Must**: mark available, remove/delete files, clear data. Merge with retention and library management. Play counts: **Should**, from Matinee's own history. |
| Blocklist action on detail page | Users with permission can blocklist an item. | **Must** ✅. Merge with family-mode "deny/hide". |

## Requests

| Feature | What it does | Matinee relevance |
|---|---|---|
| Movie request | Request a movie. Creates a MediaRequest (status Pending, Approved, Declined, Failed or Completed) and a Media record (status Unknown, Pending, Processing, Partially Available, Available, Blocklisted or Deleted). | **Must** ✅ |
| Series request with season picker | "Select Season(s)" modal with per-season episode counts and per-season status. Already requested/available seasons are locked. | **Must** ✅. The design wants season and "next season" requests. |
| Allow Partial Series Requests (global) | When off, users can only request all unavailable seasons. | **Should** |
| Allow Special Episodes Requests (global) | Whether Season 0 (specials) can be requested ("disable special seasons" setting from Jellyseerr). | **Should** |
| Monitor new seasons | Sonarr `monitorNewItems` (all/none) per server (v3.2). Decides whether future seasons are auto-grabbed. | **Must** ✅. This is Matinee's Follow, and "the next season when it comes out" request. |
| 4K requests | A separate "Request in 4K" path, kept apart from the normal request. Needs Request 4K / 4K Movies / 4K Series permissions. Media has a separate `status4k`. Needs a separate 4K Radarr/Sonarr server. | **Later**. Matinee is debrid-first. Model 4K as a quality tier on one title, not a parallel server. |
| Advanced request options | Users with Advanced Requests can pick Destination Server, Quality Profile, Root Folder, Language Profile, Tags. The anime flag swaps in the anime defaults. | **Should** (owner picks quality profile/library at request or approve time). Merge with the Sonarr/Radarr quality profile engine. |
| Request As (another user) | Admins/managers submit a request on behalf of another user. | **Should** (parent requests for a kid) |
| Bypass User Quota | Toggle in advanced options (`ignoreQuota`). v3.4 lets admins bypass quota limits. | **Should** |
| Edit request | Change seasons, server, profile or folder of a pending request ("Edit Request"). | **Should** |
| Cancel request | The requester can cancel their own pending request. | **Must** ✅ |
| Approve / Decline | From the request card, the request list, the detail page or a notification. v3.2 added a loading state on the buttons. No decline-reason field exists (not found in entity or UI). | **Must** ✅. Matinee adds Approve+Follow, Approve 24 h, and a deny note. |
| Retry failed request | `/request/{id}/retry` re-sends to Radarr/Sonarr. v3.2 marks requests Failed when the *arr is unreachable. | **Must** ✅. Internal acquisition retry, merge with Sonarr/Radarr failure handling. |
| Delete request | Admins delete requests. | **Must** ✅ |
| Request list page | Filters: All, Pending, Approved, Processing, Available, Unavailable, Failed, Deleted, Completed. Media type: All/Movie/Series. Sort: Most Recent / Last Modified, asc/desc. "Show All Requests" vs own. Paginated. | **Must** ✅. This is the approval inbox. |
| Per-user request history | `/users/{id}/requests` and the profile "Recent Requests". | **Must** ✅ (parent activity page) |
| Pending count badge | `/request/count` drives a pending-requests badge in the sidebar for managers. | **Must** ✅ |
| Request card details | Poster, requester avatar, requested-at, modified-by, seasons, 4K tag, status, server/profile shown to admins. | **Must** ✅ |
| Duplicate prevention | Can't re-request something already requested or available. The *arr scan (Enable Scan) detects items added outside Seerr. | **Must** ✅. Merge with library/catalog dedup. |
| Request status sync | Download Sync (every minute) pulls *arr queue state. Availability comes from media-server scans (Processing, then Partially Available or Available). | **Must** ✅. Internal events replace polling. |
| Availability Sync | Media Availability Sync (daily 05:00) marks media **Deleted** when it leaves the media server/*arr, so it can be re-requested. | **Must**. Merge with retention: when the janitor deletes, the title goes back to requestable/streamable, not "Available". |
| Override rules | Settings > Services > Override Rules. **Conditions**: Users, Genre, Language, Keywords. **Settings applied**: service (specific Radarr/Sonarr), quality profile, root folder, tags. v3.5 also applies them to advanced requests. | **Must**. E.g. kids' requests go to the Kids library, anime to the anime profile. Merge with the Sonarr/Radarr profile engine and Matinee's per-library rules. |
| Anime handling | Sonarr anime defaults (profile, root folder, language profile, tags, series type), picked when TMDB/TVDB flags the series as anime. | **Should**. Merge with Sonarr anime settings. |
| Request voting | `Permission.VOTE` exists in the enum but there is no UI. Treat as unused/legacy. | **Skip** (no UI exists) |
| Request notes / reasons | Not present (no comment field on requests). | **Must** ✅ as a Matinee addition. The design has a note "for the sleepover". |

## Approval workflow and auto-approve

| Feature | What it does | Matinee relevance |
|---|---|---|
| Manual approval | Requests from users without auto-approve stay Pending until someone with Manage Requests approves. | **Must** ✅ |
| Auto-Approve permissions | Auto-Approve (all), Auto-Approve Movies, Auto-Approve Series, Auto-Approve 4K (all / Movies / Series). A request from a user with the matching permission is created Approved and sent to the *arr at once. A "This request will be approved automatically" banner appears in the modal. | **Must** ✅ (adults auto-approved, kids not) |
| Automatic Approval notification | MEDIA_AUTO_APPROVED goes to managers, not to the requester who auto-approved. | **Should** |
| Auto-Request permissions | Auto-Request / Movies / Series. The Plex Watchlist Sync job (every 3 min) auto-creates requests from the user's Plex watchlist (latest 20 items) when the user enabled "Auto-Request Movies/Series" in their settings. **Plex only**. Jellyfin users get a local watchlist with no auto-request. | **Should**. Matinee equivalent: Follow/watchlist auto-grabs for adults, auto-requests for kids. |
| Enable Automatic Search (per *arr server) | Whether the *arr searches immediately on approval. | **Must** ✅ (internal: approval triggers grab, or schedules it in the download window) |
| Approval from notifications | Seerr notifications carry links only. Approve/Decline buttons in the push do not exist natively (Discord/Telegram are info-only). | **Must** ✅. Matinee adds actionable Web Push/ntfy buttons. |
| Approve for a time / watch permission | Not present. Seerr approval means "download it", not "allowed to watch". | **Must** ✅ (Matinee family mode separates watch permission from download) |

## Quotas

| Feature | What it does | Matinee relevance |
|---|---|---|
| Global Movie Request Limit | N movies per D days (default for all users). | **Must** ✅ |
| Global Series Request Limit | N **seasons** per D days (counts seasons, not series). | **Must** ✅ |
| Unlimited quota days (v3.2) | Quota over all time instead of a rolling window. | **Should** |
| Per-user override | "Override Global Limit" checkbox with a per-user movie/series limit and days. Users can't edit their own. | **Must** ✅ |
| Exemptions | Users with Manage Users are exempt. v3.4 lets admins bypass. Advanced request "Bypass User Quota". | **Must** ✅ |
| Quota display | The request modal and profile show "{remaining} of {limit}", "Not enough season requests remaining", and past-N-days totals (`/user/{id}/quota`). | **Must** ✅ |

## Users and permissions

| Feature | What it does | Matinee relevance |
|---|---|---|
| Owner account | The user created in the setup wizard (user ID 1) has full rights. Others can't edit their permissions or delete them. | **Must** ✅ |
| User types | Local user, Jellyfin user, Emby user, Plex user. Badge in the user list. | **Must** ✅ (local only; import Jellyfin/Seerr users once) |
| Permission bitmask | Admin, Manage Settings, Manage Users, Manage Requests, Request, Request Movies, Request Series, Auto-Approve (+Movies/Series), Request 4K (+Movies/Series), Auto-Approve 4K (+Movies/Series), Advanced Requests, View Requests, Auto-Request (+Movies/Series), View Recently Added, View Watchlists, Manage Issues, View Issues, Report Issues, Manage Blocklist, View Blocklist, "Blocklist media" (per the PermissionEdit UI), plus an unused Vote. Admin implies all. Parent/child checkboxes in the UI. | **Must** ✅ in simplified form. Matinee roles (Owner/Adult/Kid/Guest) with per-user toggles that map these. Merge with Jellyfin's user policy flags. |
| Manage Users limits | Managers can edit everyone but Admins. Users can't change their own permissions. | **Must** ✅ |
| Default Permissions | Settings > Users: the permissions new users get on creation. Doesn't change existing users. | **Must** (per-role defaults) |
| User list | Columns: user, requests, type, role, joined. Sortable (v3.2). Search by username/email (v3.5). Paginated. | **Must** ✅ |
| Bulk Edit | Select several users and set their permissions together. | **Should** |
| Import users | "Import Jellyfin/Emby/Plex Users" (v3.4 also syncs Plex user details). | **Must** once (migration import of Jellyfin + Seerr users). Then **Skip**. |
| Create Local User | Username, email, password, or "Automatically Generate Password" (emails a generated password; needs SMTP and Application URL). | **Must** ✅ (create user). Emailed password: **Skip**, household. |
| Delete User | Deletes the user and all their requests and data. | **Must** ✅ (prefer keeping history, or ask) |
| Sign-in methods | Enable Local Sign-In (email + password). Enable Jellyfin/Emby/Plex Sign-In. Enable New Jellyfin/Emby/Plex Sign-In (unimported media-server users can sign in and get Default Permissions). Jellyfin/Emby **Quick Connect** (v3.4). Plex OAuth. | **Must** ✅: local passwords. Matinee adds passkeys, profile picker and PIN. **Should**: a Quick Connect-style code login for TV/desktop pairing. Skip media-server SSO (Matinee is the server). |
| Password reset | "Forgot password" email flow with an expiring GUID link (`/resetpassword/{guid}`). For Jellyfin users, a link to Jellyfin's forgot-password page (configurable URL). | **Should** (owner resets via UI). Email flow: **Later**. |
| Password change | Profile > Password, minimum 8 characters. Media-server-imported users can set one for local login. | **Must** ✅ |
| Linked accounts | Profile > Linked Accounts: link/unlink a Plex or Jellyfin account (incl. Quick Connect) to a local user. | **Skip** (no external media server) |
| Sessions | Cookie sessions stored in the DB (Session entity). | **Must** ✅. Merge with the device list and sign-out. |
| Avatars | From Gravatar / Plex / Jellyfin (avatar proxy with ETag caching). | **Must** ✅ (local avatars) |
| Fetch user by Jellyfin ID (v3.3) | API route. | **Skip** (Jellyfin replaced) |

## User settings (profile)

| Feature | What it does | Matinee relevance |
|---|---|---|
| General: Display Name, Email | Email is read-only for Plex users. | **Must** ✅ |
| General: Display Language | Overrides the global UI language. | **Should** |
| General: Discover Region, Discover Language, Streaming Region | Per-user overrides. | **Later** |
| General: Movie/Series Request Limit override | Admin-only per-user quota. | **Must** ✅ |
| General: Auto-Request Movies / Series | Plex watchlist auto-request toggles. | **Should** (Matinee watchlist to Follow) |
| Account Type / Role display | Shows Owner/Admin/User and the account type. | **Must** ✅ |
| Notifications: Email | Per-user enable, notification type selection, **PGP public key** to encrypt mail to them. | **Later** (email). PGP: **Skip**, overkill for household. |
| Notifications: Web Push | Enable/disable, notification types, **Manage Devices** (list and delete push subscriptions per browser/device). | **Must** ✅. Merge with the device list. |
| Notifications: Discord | Per-user Discord IDs for mentions (v3.3 allows several IDs). | **Skip** (household uses push/ntfy) |
| Notifications: Pushbullet | Per-user access token and types. | **Skip** (not used) |
| Notifications: Pushover | Per-user application token, user key, sound. | **Later** |
| Notifications: Telegram | Per-user chat ID, message thread ID, send silently. | **Later** |
| Per-user notification type selection | Users choose which events they get per agent. Email and Web Push default to all. Others default to none. | **Must** ✅ |
| Permissions tab | Shows permissions, editable by managers only. | **Must** ✅ |
| Profile page | Header with avatar, role and join date. Total requests, movie/series requests over the past N days with quota remaining. Recent Requests row. **Recently Watched** (Tautulli, Plex only). Watchlist row. | **Must**. Matinee has real watch history built in. |
| Watchlist page | `/profile/watchlist`, `/users/{id}/watchlist` (needs View Watchlists to see others'). | **Must** ✅ |

## Issues

| Feature | What it does | Matinee relevance |
|---|---|---|
| Report an Issue | Type: Video, Audio, Subtitle, Other. Affected Season / Affected Episode (or All Seasons/All Episodes, Extras). Required description. Created from the detail page. v3.4 API lets you create on behalf of a user via `userId`. | **Must** ✅. Matinee should act on it: "bad release, blocklist and re-grab"; subtitle issues go to the subtitle engine. Merge with Bazarr/Sonarr/Radarr "blocklist and search again". |
| Issue list | Filter Open/Resolved/All, sort by added/modified, paginated. Count endpoint for a badge. | **Must** ✅ |
| Issue detail and comments | Threaded comments (create, edit, delete own), shows reporter, media and affected episode. Links to Radarr/Sonarr and the media server. | **Should** |
| Resolve / Reopen | Users with Manage Issues (or the reporter, for reopen) change status. | **Must** ✅ |
| Issue permissions | Report Issues, View Issues, Manage Issues. | **Must** ✅ (kids can report "no sound", parents manage) |
| Issue notifications | ISSUE_CREATED, ISSUE_COMMENT, ISSUE_RESOLVED and ISSUE_REOPENED go to managers and the reporter. | **Must** ✅ (merge into the single notification system) |
| Open issues on the detail page and in Manage | Badge and list on the media page. | **Should** |

## Watchlist

| Feature | What it does | Matinee relevance |
|---|---|---|
| Local watchlist | A Watchlist entity per user (tmdbId, type). Add/remove on the detail page. Discover "Your Watchlist" row and page. `/watchlist`, `/watchlist/{tmdbId}`. | **Must** ✅. Merge with favourites/Follow and Up next. |
| Plex watchlist sync | Reads plex.tv watchlists every 3 min and auto-requests (see Auto-Request). | **Skip** (Plex not used) |
| View others' watchlists | Permission "View {mediaServer} Watchlists". | **Should** (parent sees kid's list) |
| Trakt/Letterboxd watchlist sync | Not present in Seerr. Radarr/Sonarr import lists do this instead. | Merge with Radarr/Sonarr import lists |

## Blocklist (formerly "blacklist")

| Feature | What it does | Matinee relevance |
|---|---|---|
| Manual blocklist | Blocklist a movie or series. Its status becomes Blocklisted and it can't be requested. Records who blocklisted it and when. `/blocklist`, `/blocklist/{tmdbId}`. The old `/blacklist` API path is still kept. | **Must** ✅. Merge with family-mode deny and per-kid hidden lists. Matinee needs per-kid scope, Seerr is global only. |
| Collection blocklist (v3.2) | Blocklist every movie in a TMDB collection at once. | **Should** |
| Blocklist Content with Tags | Admin enters TMDB keyword tags. The "Process Blocklisted Tags" job (weekly, Sun 01:30 by cron `0 30 1 */7 * *`) fetches TMDB discover pages per tag and blocklists matches. Removing a tag un-blocklists its media. | **Must** as a dynamic rule, not a weekly job: Matinee family auto-allow/deny rules (keywords, genres, ratings) evaluated live. |
| Limit Content Blocklisted per Tag | Pages per tag (20 items/page) the job processes. | **Skip** (live rule evaluation instead) |
| Blocklist Region / Language (v3.2) | Limit the tag scan to a region or language. | **Skip** (live rules instead) |
| Blocklist page | Lists blocklisted media (name, type, TMDB ID, date, by user). Filters Manual / Blocklisted Tags / All. Remove from blocklist. | **Must** ✅ (per-kid view) |
| Blocklist permissions | Manage Blocklist, View Blocklist, Blocklist media. | **Must** ✅ (owner/parents only) |
| Hide Blocklisted Items | See Discover. | **Should** |

## Notifications

### Event types (bitmask)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Request Pending Approval | Sent to users with Manage Requests. | **Must** ✅ (with action buttons) |
| Request Automatically Submitted | Sent when the watchlist auto-request fired. | **Should** |
| Request Approved | Sent to the requester. | **Must** ✅ |
| Request Automatically Approved | Sent to managers, not to the self-approver. | **Should** |
| Request Declined | Sent to the requester. | **Must** ✅ |
| Request Available | Sent to the requester when it's playable. | **Must** ✅ ("ready to watch") |
| Request Processing Failed | Sent to managers when sending to the *arr fails. | **Must** ✅. Merge with acquisition failure and health alerts. |
| Issue Reported / Comment / Resolved / Reopened | Issue lifecycle. | **Must** ✅ |
| Test notification | A "Test" button per agent. | **Must** |
| Per-agent type mask | Each agent has its own enabled event types (NotificationTypeSelector). | **Must** ✅ |
| Admin notification routing | Managers get admin events, but never for their own actions (the self-filter in `shouldSendAdminNotification`). | **Must** ✅ |
| Embed Poster | Per-agent toggle to include the poster image (v3.5 added it for Gotify). | **Must** for push (the design shows the poster). |
| Server-side i18n (v3.3) | Notification text translated. Per-agent Locale, and Discord "use user locale". | **Later** |

### Agents

| Agent | Options | Matinee relevance |
|---|---|---|
| Email (SMTP) | Sender name, sender address, SMTP host, port, encryption (None / STARTTLS / implicit TLS via `secure`, `ignoreTls`, `requireTls`), auth user/pass, allow self-signed, PGP private key + password (signing), "Require User Email", use public Seerr logo (v3.3). HTML templates (also used for password reset and generated-password mail). | **Later** (household uses push) |
| Web Push | Browser push via VAPID keys (generated in settings). Per-device subscriptions. Enabled per user. Needs HTTPS and the Application URL. | **Must** ✅. Matinee's main channel. Merge with all other apps' notifications. |
| Discord | Webhook URL, bot username, bot avatar URL, notification role ID, thread ID (v3.4), enable mentions, locale, use user locale. | **Skip** (not used by household) |
| Slack | Webhook URL, locale. | **Skip** (not used by household) |
| Telegram | Bot API token, bot username, chat ID, message thread ID, send silently. Per-user chat IDs. | **Later** |
| Pushbullet | Access token, channel tag. Per-user tokens. | **Skip** (not used by household) |
| Pushover | Application token, user key, sound (fetches sound list). Per-user tokens. | **Later** |
| Gotify | Server URL, application token, priority, locale, embed poster. | **Later** (generic self-hosted push) |
| ntfy | Server URL, topic, tags (v3.5), auth: username/password or token, priority (v3.2), markdown formatting (v3.2), locale. | **Must** ✅. The design wants ntfy with action buttons like screentime. Seerr's ntfy has no action buttons. |
| Webhook | URL, Authorization header, custom headers (v3.2), JSON payload template with `{{variable}}` placeholders (notification_type, event, subject, message, image, media fields incl. tmdbId/tvdbId/imdbId (v3.2), Plex ratingKey (v3.3), request fields, issue fields, comment fields, extra). Dynamic placeholders ("supportVariables", from Jellyseerr). | **Should**. Generic outbound webhook for Home Assistant / Hearth. Merge with *arr Connect webhooks into one event bus. |

## Settings > General

| Feature | What it does | Matinee relevance |
|---|---|---|
| API Key | Admin-level key, copy/regenerate, or set by the `API_KEY` env var. Used by integrations (e.g. Homepage tiles). | **Must** ✅. Merge with the one API key and token system for all subsystems. |
| Application Title | Rebrands the UI name. | **Skip** (always Matinee) |
| Application URL | Public URL for email links and push. | **Must** ✅ (needed for push and Chromecast URLs) |
| Enable Image Caching | Proxies and caches TMDB images in `config/cache/images`. The cleanup job runs daily. | **Must** ✅. Merge with the artwork cache from Jellyfin metadata. |
| Display Language | Default UI locale (42 locale files incl. en, de, fr, es, es_MX, nl, pt_BR, zh_Hans, ja, …; v3.2 added Estonian, Luxembourgish, Vietnamese; 3.0 added Turkish and Basque). | **Later** (household is English). Keep strings externalized. |
| Discover Region / Discover Language / Streaming Region | Global defaults. | **Should** |
| Blocklist region/language/tags/limit | See Blocklist. | See Blocklist |
| Hide Available / Hide Requested / Hide Blocklisted | See Discover. | See Discover |
| Allow Partial Series Requests / Allow Special Episodes Requests | See Requests. | See Requests |
| YouTube URL | Alternative trailer host. | **Later** |
| Version Check | Checks GitHub for updates (v3.4 made it optional). The About page shows "Up to Date" / "Out of Date". | **Skip** (Nix-managed updates) |

## Settings > Users

| Feature | What it does | Matinee relevance |
|---|---|---|
| Enable Local Sign-In | Email + password login on or off. | **Must** ✅ |
| Enable media-server sign-in / new media-server sign-in | SSO via Jellyfin/Emby/Plex, and auto-creating users on first login. | **Skip** (Matinee is the server) |
| Global Movie / Series Request Limit | See Quotas. | **Must** ✅ |
| Default Permissions | See Users. | **Must** |

## Settings > Media server (Jellyfin / Emby / Plex)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Jellyfin connection | Hostname, port, SSL, URL base, API key, external URL ("Play on" links), forgot-password URL, server ID. | **Skip** (Matinee replaces Jellyfin) |
| Library selection | Pick which libraries to scan, Sync Libraries (v3.5: POST sync / PUT enable). | **Skip** (own library). Concept merges with Matinee library definitions. |
| Recently Added Scan / Full Library Scan | Jellyfin every 5 min / daily 03:00. Plex has the same. | **Skip** (internal events) |
| Plex settings | Server picker from plex.tv, web app URL, Plex token refresh job, custom metadata provider GUID schemes (v3.5). | **Skip** (Plex not used) |
| Tautulli | Hostname, port, SSL, URL base, API key, external URL. Powers "Played By" and "Recently Watched". | **Skip** (Plex-only; own history) |
| Emby | Same fields as Jellyfin. | **Skip** (not used) |

## Settings > Services (Radarr / Sonarr)

| Feature | What it does | Matinee relevance |
|---|---|---|
| Multiple Radarr/Sonarr servers | Add/edit/delete servers. Each has Server Name, Default Server, **4K Server**, hostname, port, SSL, API key, URL Base, External URL, Test connection (loads profiles, folders, tags). | **Skip** for the connection fields (acquisition is internal). The concept of several "targets" becomes Matinee libraries (e.g. Movies, Kids Movies, 4K). |
| Quality Profile (default) | The default profile for requests to this server. | **Must** ✅. Merge with the quality profile engine (one engine from Sonarr/Radarr/Sportarr). |
| Root Folder | Default path for requests. | **Must** ✅. Merge with library roots. |
| Minimum Availability (Radarr) | Announced / In Cinemas / Released. | **Must** ✅. Merge with Radarr minimum availability and Matinee Follow timing. |
| Language Profile (Sonarr, legacy v3) | Default language profile. | **Skip** (Sonarr v4 removed them; use quality profile + language rules) |
| Tags | Default *arr tags applied to requests. | **Should**. Merge with the unified tag system. |
| Tag Requests | Auto-creates and applies a per-user tag (e.g. `1 - ben`) on the *arr item, so you can see who requested it. | **Must** ✅ as data: Matinee stores the requester on the title directly. Feeds retention ("delete kid's show when no one watches"). |
| Series Type / Anime Series Type (Sonarr) | Standard / Daily / Anime. | **Should**. Merge with Sonarr series type. |
| Anime Quality Profile / Root Folder / Language Profile / Tags | Anime-specific defaults. | **Should** (merge with Sonarr) |
| Season Folders (Sonarr) | Enable season folders. | **Should**. Merge with Sonarr naming/media management. |
| Monitor New Seasons (Sonarr, v3.2) | `monitorNewItems` all/none. | **Must** ✅ (Follow) |
| Enable Scan | Syncs *arr library state into Seerr to stop duplicate requests and show status. | **Must** ✅ (implicit: one database) |
| Enable Automatic Search | Searches on approval (`preventSearch` inverse). | **Must** ✅ (implicit) |
| Override Rules | See Requests. | **Must** |
| Sonarr lookup | `/service/sonarr/lookup/{tmdbId}` maps TMDB to TVDB for Sonarr. | **Must** ✅ (internal ID mapping: TMDB/TVDB/IMDb) |
| Servarr API request timeout | Network setting, default 10 s (v3.1). | **Skip** (no internal HTTP) |
| Help tooltips in service setup (v3.2) | Inline help. | **Must** ✅ (Ben's beginner-friendly rule: tooltips everywhere) |

## Settings > Metadata

| Feature | What it does | Matinee relevance |
|---|---|---|
| Metadata Provider Selection | Choose TMDB or **TheTVDB** for Series and separately for Anime (from Jellyseerr, in 3.0). Provider status (Operational / Does not work / Not Tested) with a Test button. | **Should**. Merge with Jellyfin/Sonarr metadata providers into one metadata engine (TMDB primary, TVDB for episode order, anime mapping). |

## Settings > Notifications

| Feature | What it does | Matinee relevance |
|---|---|---|
| Per-agent pages | Enable, options, types, embed poster, test (see Agents). | **Must** ✅ (one settings page for all of Matinee's events) |

## Settings > Jobs & Cache

| Feature | What it does | Matinee relevance |
|---|---|---|
| Scheduled jobs list | Name, type, next run, Run Now, **Cancel** running job, **edit schedule** (`/settings/jobs/{id}/schedule`). | **Must** ✅. Merge with the Sonarr/Radarr System > Tasks page into one task scheduler UI. |
| Jobs (defaults) | Plex Recently Added Scan (every 5 min). Plex Full Library Scan (03:00). Plex Watchlist Sync (every 3 min). Plex Refresh Token (05:00). Jellyfin Recently Added Scan (every 5 min). Jellyfin Full Library Scan (03:00). Radarr Scan (04:00). Sonarr Scan (04:30). Media Availability Sync (05:00). Download Sync (every minute). Download Sync Reset (01:00). Image Cache Cleanup (05:00). Process Blocklisted Tags (weekly 01:30). | **Must** in kind: Matinee keeps availability, image-cache and download-sync equivalents. Media-server/*arr scans: **Skip** (single DB). |
| API cache stats | Per external-API cache (TMDB, Radarr, Sonarr, Plex.tv, GitHub, …) with hits/misses/keys/size and Flush Cache. | **Should** (TMDB cache visibility) |
| Image cache stats | Size and count of cached images. | **Should**. Merge with the disk budget/status page. |
| DNS cache entries | List and flush DNS cache entries (`/settings/cache/dns/{entry}/flush`). | **Skip** (not needed at home) |

## Settings > Network

| Feature | What it does | Matinee relevance |
|---|---|---|
| Enable Proxy Support (trust proxy) | Honor X-Forwarded-For behind a reverse proxy. | **Must** (Matinee sits behind Caddy/nginx/Tailscale) |
| Enable CSRF Protection | Blocks state-changing external API calls without a CSRF token. HTTPS only. | **Must** (build in by default) |
| Force IPv4 Resolution First | Prefer IPv4. | **Later** |
| DNS Caching | With forced min/max TTL. | **Skip** (not needed at home) |
| HTTP(S) Proxy | Outbound proxy: hostname, port, SSL, user, password, bypass filter, bypass local addresses. | **Should**. Merge with Prowlarr indexer proxies and the VPN routing decision (route indexer/debrid traffic via PIA when chosen). |
| API Request Timeout | Timeout for *arr calls. | **Skip** (internal) |

## Settings > Logs

| Feature | What it does | Matinee relevance |
|---|---|---|
| Live log viewer | Columns: timestamp, severity, label, message. Filter Debug / Info / Warning / Error / All. Search. Pause/Resume. "View Details" with extra JSON data. Copy to clipboard. | **Must** ✅. Merge with the *arr log viewers into one log page with a subsystem label. |
| Log files | Rotated files in `config/logs`. | **Must** ✅ (journald + in-app ring buffer) |

## Settings > About

| Feature | What it does | Matinee relevance |
|---|---|---|
| About page | Version, up-to-date status, total media, total requests, data directory, time zone, links to docs, Discord, GitHub discussions, donate. | **Should**. Merge with the System > Status page. |

## Setup, security, operations

| Feature | What it does | Matinee relevance |
|---|---|---|
| Setup wizard | First run: choose media server type, sign in as owner, configure the media server and libraries, configure Radarr/Sonarr, finish. `/settings/initialize`. | **Must** ✅ in kind: first-run wizard (owner account, libraries, debrid key, qBittorrent, import from the old stack). |
| Migration from Overseerr/Jellyseerr | Automatic DB migration on first boot (`overseerrMerge.ts`). | **Must** ✅ in kind: import Seerr users and requests (in the DESIGN migration plan). |
| Database | SQLite (default) or PostgreSQL (`DB_POOL_SIZE` v3.3). | **Must** ✅ (one DB for the whole app) |
| Backups | No built-in backup. Docs say copy `settings.json` + the DB (SQLite `.backup`, `pg_dump`). | **Must** ✅. Matinee should have scheduled built-in backups. Merge with *arr System > Backup. |
| Reverse proxy / subfolder docs | Guides for nginx/Caddy/Traefik/SWAG. Seerr does not support a URL base subfolder natively (docs cover workarounds). | **Should** (support behind proxy) |
| Fail2ban | Docs for log-based banning of failed logins. | **Should**. Built-in login rate limiting. |
| Self-signed certs | `NODE_EXTRA_CA_CERTS` guide. | **Skip** (no external *arr) |
| Signed artifacts / SBOM | Verification docs. | **Skip** (Nix-built) |
| Terraform/OpenTofu provider | Community provider for settings as code. | **Skip**. Nix module config instead. |
| Helm chart | Kubernetes deploy (v3.1 existing PVC). | **Skip** (Nix/docker) |
| User-Agent on outbound requests (v3.5) | Identifies Seerr to APIs. | **Should** (generic UA, per privacy rules) |
| Self-hosted font (v3.1) | No Google Fonts call. | **Must** (privacy) |
| PWA | Installable, push service worker, PWA header. Mobile-friendly layout. | **Must** (design: PWA) |
| Status checker | Prompts a reload when the server version changes. "App data warning" when the config volume isn't mounted. | **Should** |
| REST API | Full OpenAPI spec (`seerr-api.yml`, `/api-docs`), API key or cookie auth. | **Must** ✅. Matinee API for Hearth widget, desktop client, Homepage. |
| Demo mode (v3.5) | A "demo feature" (exact scope unclear from the release notes). | **Skip** (not needed at home) |

---

## Integration notes

Overlaps with the other replaced apps, and how Matinee should unify them:

1. **One request/approval engine = family mode.** Seerr's request means "download it". Matinee splits it into two linked grants: **watch permission** (kid may see/play) and **acquisition mode** (Stream/Cache/Follow/Keep). Approve, Approve+Follow, Approve 24 h and Deny all write to the same request record. Keep Seerr's request and media status vocabulary (Pending/Approved/Declined/Failed/Completed; Unknown, Pending, Processing, Partially Available, Available, Deleted) so imported history maps 1:1. Add a request note and a deny reason, which Seerr lacks.
2. **One permission model.** Seerr's 30-flag bitmask, Jellyfin's user policy (parental rating, allowed libraries, download/transcode rights) and Matinee roles collapse into roles with per-user toggles. Keep Seerr's useful splits: request vs auto-approve, movies vs series, view-others' requests, report/manage issues, manage blocklist, plus quota exemption. Drop the 4K-specific duplicate flags unless 4K tiers are built.
3. **One quality-profile/library engine.** Seerr's per-server defaults (profile, root folder, minimum availability, tags, series type, anime overrides, season folders, monitor new seasons) and **override rules** (users/genre/language/keywords to profile/folder/tags) become Matinee's library + profile rules, shared with the Radarr/Sonarr/Sportarr audit. "4K server" becomes an optional quality tier on the same title (status per tier), not a second instance.
4. **One rule engine for family mode and the blocklist.** Seerr's global blocklist (manual, collection, keyword-tag job) plus family auto-allow rules (max rating, genres, collections) and Discover filters (certification, keywords, exclude keywords) use one filter-expression model, evaluated live per profile. Weekly tag scans are replaced by live checks. Scope can be global, per kid or all kids.
5. **One notification system.** Seerr events (request pending/approved/auto-approved/auto-requested/declined/available/failed, issue created/comment/resolved/reopened) join the *arr events (grab, import, upgrade, health), the janitor's (deletions, disk), the VPN's and subtitles'. Agents: Web Push and ntfy with **action buttons** first, then a generic webhook (Seerr-style templating) and Gotify/Telegram/Pushover/email later. Keep the per-user, per-agent event mask, embed-poster, test button and the self-action suppression.
6. **One watchlist.** Seerr's watchlist, Jellyfin favourites, Stremio library and *arr import lists (Trakt etc.) become one per-user list that can drive Follow (adults) or auto-request (kids, needing approval), which is Seerr's Auto-Request permission.
7. **One catalog/search/detail page.** Seerr's TMDB discover rows and filters, Jellyfin library browsing and Stremio add-on catalogs share one row engine and one detail page. Status badges show library state, request state, download progress and mode in one place. ID-prefix search (`tmdb:`/`imdb:`/`tvdb:`) is cheap and worth keeping.
8. **Issues drive actions.** A Seerr issue is just a ticket. In Matinee, "Video/Audio" issues can trigger "blocklist this release and re-grab" (the Sonarr/Radarr blocklist), and "Subtitle" issues trigger a subtitle re-search/sync (Bazarr). Resolution notifies the reporter.
9. **Availability tied to retention.** Seerr's Availability Sync (Deleted status, re-requestable) merges with media-janitor: when retention deletes a file, the title returns to Stream mode and stays watch-approved for the kid. The requester (Seerr "Tag Requests") is stored natively and used by retention rules.
10. **One jobs/logs/cache/about/backup surface.** Seerr's Jobs & Cache, Logs, About and Network pages merge with the *arr System pages (Tasks, Logs, Backup, Status, Health) into one System section with subsystem labels.
11. **Things to drop**: media-server connection settings, library scans, Plex/Tautulli/Emby, linked accounts, *arr connection settings and timeouts, DNS cache, application title, version check, Terraform/Helm.

### Uncertain
- `Permission.VOTE` and `REQUEST_VIEW`-style legacy flags: VOTE has no UI in the current source.
- The v3.5 "demo feature" scope is not documented.
- No decline-reason or request-comment field was found in the current entities or UI.
