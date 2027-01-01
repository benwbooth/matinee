# Matinee Web

Run `python3 browser/build.py /tmp/matinee-preview` to build outside the live tree.
Run `python3 browser/build.py` to regenerate the tracked files in `web/`.
The native Matinee systemd service serves that directory. Its asset version is
calculated at startup, so the service must restart for cached browsers to see
a new version. On the development host the build watcher handles that restart.

The build needs BenLang, Clang with the wasm32 target, wasm-ld, Node and
the shared browser ABI at ../home-services/benui (override with BENUI_WEB).
Set CLANG and WASM_LD to override tool lookup. Rebuild after changes to the
desktop QML, browser sources or shared ABI.

The build reads the desktop navigation, theme, sign-in fields and downloaded
badge. The build translates the desktop EpisodeRow button order, visibility
conditions, tooltips and actions into BenLang for Wasm. It also reads the
next-episode countdown from PlayerView. Unrecognized action bindings fail
the build. The shell and control templates are rendered by BenUI in shell.ben.
The dynamic browser views are still separate from the native desktop views.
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
