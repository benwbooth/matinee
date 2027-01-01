# Matinee Web

The shared desktop UI preview is built with
`python3 browser/build-shared.py out/shared-web-preview`. It packages the complete
original `qml/` component graph using BenUI's native parser. `native.mjs` supplies
HTTP, cookie sessions, settings, wake locks and browser media; it contains no
replacement views. The production default remains on the older build until all
shared workflow and visual gates pass.

Run `MATINEE_SHARED_WEB=out/shared-web-preview node browser/test.cjs --shared`
with Node SQLite, Playwright, Chromium, ffmpeg and a current server binary.
`MATINEE_SERVER_BIN`, `PLAYWRIGHT`, `CHROMIUM` and `MATINEE_CAPTURE_DIR` select
those dependencies and capture output. This test creates and removes its own
database/account, exercises setup, session restoration, a populated scrolling
library, details and silent playback, and checks runtime diagnostics. It never
changes a live account or downloads recordings.

The following describes the older production build.

Run `python3 browser/build.py /tmp/matinee-preview` to build outside the live tree.
Run `python3 browser/build.py` to regenerate the tracked files in `web/`.
The native Matinee systemd service serves that directory. Its asset version is
calculated at startup, so the service must restart for cached browsers to see
a new version. On the development host the build watcher handles that restart.

The build needs BenLang, Clang with the wasm32 target, wasm-ld, Node and
the shared browser ABI at ../home-services/benui (override with BENUI_WEB).
Set CLANG and WASM_LD to override tool lookup. Rebuild after changes to the
desktop QML, browser sources or shared ABI.

The desktop build generates BenUI trees in src/ui from qml. Keep both
in sync before building the web client. retained.py reads those trees and
projects selected groups, labels and actions into BenUI HTML templates.
These include PosterCard, EpisodeRow, calendar chips, request and history
rows, Discover actions and the StreamsPanel release layout. The controller
clones templates and supplies dynamic data and handlers at runtime.

build.py also reads the desktop navigation, theme, login fields, downloaded
badge, EpisodeRow action bindings, player icon paths and transport order.
Unknown episode actions fail the build. Native scene rendering and the
window system are not loaded in the browser. CSS, event handling and
some views are browser-specific.
The controller sources in browser/ compile together into matinee.ben.wasm.
They own routing, view state, requests, profile actions and playback including
fMP4 playlist parsing. The shared bridge is also the push worker. The generated
web directory has no application-specific JavaScript or Cargo dependency.

Run `node browser/test.cjs` with Node 24, Playwright, ffmpeg, the Matinee SQL
migrations and a built server. Set MATINEE_SERVER_BIN for a custom executable
and CHROMIUM for an installed browser. The test runs a loopback instance with
a temporary database and synthetic media. `node browser/test.cjs --live`
checks the deployed assets and signed-out screen without submitting credentials.

The browser build translates the desktop SubtitlePanel section order, timing
and size controls, language picker, and PlayerView crop sampling parameters.
The browser host exposes raw frames and frequency bins. The Wasm controller
detects borders and aligns streaming captions. It samples 20 seconds of
playback and declines low-confidence adjustments. Saved subtitles use the
same extraction, shift and speech sync endpoints as desktop.

Crop rendering needs CSS object-view-box. Stream sync needs media element
capture and Web Audio. Browsers without these APIs retain manual timing and
uncropped playback. Browser playback accepts text tracks, not bitmap tracks.
