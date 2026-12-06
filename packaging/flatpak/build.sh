#!/bin/sh
# Runs inside flatpak-builder (see io.github.benwbooth.Matinee.yml).
set -eu

export QMAKE="$(command -v qmake6 || command -v qmake)"
echo "Qt $("$QMAKE" -query QT_VERSION)"

cargo build --release --locked -p matinee-desktop

install -Dm755 target/release/matinee-desktop /app/bin/matinee-desktop
install -Dm644 packaging/linux/io.github.benwbooth.Matinee.desktop /app/share/applications/io.github.benwbooth.Matinee.desktop
install -Dm644 packaging/linux/io.github.benwbooth.Matinee.metainfo.xml /app/share/metainfo/io.github.benwbooth.Matinee.metainfo.xml
install -Dm644 crates/desktop/icons/matinee.svg /app/share/icons/hicolor/scalable/apps/io.github.benwbooth.Matinee.svg
install -Dm644 packaging/icons/matinee-512.png /app/share/icons/hicolor/512x512/apps/io.github.benwbooth.Matinee.png
install -Dm644 crates/desktop/data/framegen.vpy /app/share/matinee/framegen.vpy
