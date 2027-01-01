# Matinee Web

Run `python3 browser/build.py /tmp/matinee-preview` to build outside the live tree.
Run `python3 browser/build.py` to regenerate the tracked files in `web/`.
The native Matinee systemd service serves that directory. Its asset version is
calculated at startup, so the service must restart for cached browsers to see
a new version. On the development host the build watcher handles that restart.

The build uses BenLang, Clang with the wasm32 target and wasm-ld. Set CLANG
and WASM_LD to override tool lookup. Rebuild after editing the desktop QML,
`shell.ben`, `app.ben` or `style.css`. The build reads the desktop navigation
models, sign-in controls, theme, playback helpers and episode actions. It fails
if the expected QML fields or controls are missing.

- `shell.ben` renders BenUI HTML for the shell and reusable controls.
- `app.ben` compiles to `matinee.ben.wasm` and controls routing, data traversal
  and which actions each view presents.
- `web/main.js` hosts the module, handles HTTP, DOM events, dialogs and playback.
  It uses per-render handles for API objects. Only numbers and UTF-8 string
  literals cross the WebAssembly boundary. `web/player.js` handles HTML video
  and HLS. Browser-specific layout and controls differ from the native window.
- `web/index.html`, `web/desktop.js`, `web/benui.css` and `web/matinee.ben.wasm`
  are generated. The served app needs no Cargo build.

Run `node browser/test.cjs` with Node 24, Playwright, ffmpeg, the Matinee SQL
migrations and a built server. Set MATINEE_SERVER_BIN for a custom executable
and CHROMIUM for an installed browser. The test runs a loopback instance with
a temporary database and synthetic media. `node browser/test.cjs --live`
checks the deployed assets and signed-out screen without submitting credentials.
