# Matinee for the desktop

Rust + Qt Quick (cxx-qt) client for a Matinee server. Plays with libmpv
(OpenGL render API, `cpp/mpv_gl.cpp`, from grove's player); window chrome,
menus and controls are the shared kit from sheaf/hearth (`qml/G*.qml`,
`Mac*.qml`, `Chrome*.qml`).

- `src/bridge.rs`: the `Matinee` controller. Every server call runs on a
  worker thread and answers through `asyncReply(key, json)`
  (`qml/Async.qml`: `Async.get(App.m, path, done)`).
- `src/api.rs`: HTTP (ureq) with the web app's session cookie.
- `src/session.rs`: server address in `~/.config/matinee-desktop/settings.json`,
  the session token in the keyring (oo7, Secret Service; a 0600 file when
  there is none or `MATINEE_NO_KEYRING` is set).
- `src/mpv.rs`: libmpv driven from Rust (`MpvPlayer`), plus async property
  reads (`fetch` → `propertyReply`) for Auto Crop.
- `src/session.rs` also hands Hearth's Upcoming menu its calendar: signed in,
  the app makes this person's private JSON calendar feed (only when there is
  none yet) and writes its address to
  `~/.config/matinee-desktop/calendar-feed.json` (0600); signing out deletes
  both. One Matinee per person: a start while one runs hands
  over (the launcher's activation token, then `--title ID`/`title=ID` or just
  show) on `$XDG_RUNTIME_DIR/matinee-desktop.sock` and quits; the running one
  raises and focuses its window. `matinee-desktop.lock` there stops two
  starts at once. Tests (`MATINEE_TEST`, `--screenshot`) never take part, and
  a private `XDG_RUNTIME_DIR` has its own.
- `cpp/native.cpp`: the app, a network access manager that adds the
  cookie to artwork requests (with a disk cache), idle inhibit over D-Bus.

Build: `nix develop .#desktop -c cargo build -p matinee-desktop` (the
desktop's Qt from the `nixpkgs-qt` input), package `nix build .#desktop`.

## Testing headless

Never against the live server with real accounts: run a scratch server on a
copy of the database with `MATINEE_NO_TASKS=1` (no clean-up, grabs or
imports touch the real drive), create a throwaway owner through
`POST /api/setup`, and hand its cookie to the client:

    MATINEE_SERVER=http://127.0.0.1:8897 MATINEE_TOKEN=<cookie value> MATINEE_NO_KEYRING=1 \
    MATINEE_PLAYER_AO=null XDG_CONFIG_HOME=<tmp> XDG_CACHE_HOME=<tmp> \
    QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1 \
    MATINEE_TEST="page=movies;wait=12;shot=movies;title=119;wait=12" \
    matinee-desktop --screenshot out.png

Steps (qml/Main.qml testSteps): `page=`, `title=ID`, `search=`, `play={json}`,
`crop`, `controls`, `mpv=prop:value`, `act=`, `sheet=`, `wait=N`, `shot=NAME`.
Playback needs GL: run under `xvfb-run` with `QT_QPA_PLATFORM=xcb` and the
nixpkgs-qt Mesa (`LD_LIBRARY_PATH=<mesa>/lib __GLX_VENDOR_LIBRARY_NAME=mesa
LIBGL_DRIVERS_PATH=<mesa>/lib/dri MATINEE_PLAYER_HWDEC=no`), and point
`DBUS_SESSION_BUS_ADDRESS` at nothing so tests never reach the real session.
