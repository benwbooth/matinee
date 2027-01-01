# Matinee Web

Run `python3 browser/build.py` to build the tracked web application from the same
`qml/Main.qml` and components used by the desktop. Pass an output directory to
stage an isolated build. The browser adapter supplies HTTP, cookie sessions,
settings, wake locks and video playback.

Run `node browser/test.cjs --shared` with the current server, Playwright, Chromium,
Node SQLite and ffmpeg. The suite creates an isolated local account, exercises a
populated library, checks calendar posters in all four modes, plays silent video,
and verifies restoration after reload. Set `MATINEE_SHARED_WEB` for staged assets.

## Previous frontend regression suite

The old web-specific acceptance suite requires its corresponding assets.
Use `python3 browser/build-legacy.py /tmp/matinee-legacy` and
`MATINEE_TEST_WEB=/tmp/matinee-legacy node browser/test.cjs` to reproduce that reference.
