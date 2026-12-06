# Matinee

**A fast, Stremio-style home media server and native desktop app built in Rust and Qt Quick.**

Browse your catalog and press **Play** to stream instantly with `libmpv`—or cache and pre-download episodes ahead of time on a schedule, manage family accounts and kid requests, search indexers and debrid caches, sync subtitles, and replace an entire media stack (`Jellyfin`, `Stremio`, `Sonarr`, `Radarr`, `Prowlarr`, `Seerr`, `Bazarr`) with one Rust binary.

<p align="center">
  <img src="docs/screenshots/home.png" alt="Matinee Home" width="88%">
</p>

<details>
<summary>More screenshots (Movies library, Title page, Calendar)</summary>
<p align="center">
  <img src="docs/screenshots/movies.png" alt="Matinee Movies Library" width="88%">
</p>
<p align="center">
  <img src="docs/screenshots/title.png" alt="Matinee Title Details" width="88%">
</p>
<p align="center">
  <img src="docs/screenshots/calendar.png" alt="Matinee Calendar" width="88%">
</p>
</details>

---

## Features

- **Instant Streaming & Direct Play (`libmpv`)** — Plays every container and codec directly without transcoding via `libmpv` with hardware decoding (VA-API on Linux, VideoToolbox on macOS, D3D11VA on Windows), per-title resume points, audio/subtitle track switching, and **Auto Crop** black-bar detection.
- **Per-Title Modes & Scheduled Pre-Downloads** — Choose **Stream** (nothing kept on disk), **Cache** (keep streamed files until retention cleans them), **Follow** (pre-download upcoming episodes and quality upgrades during your download window, plus *"Keep next N ready"*), or **Keep** (exempt from cleanup).
- **All-in-One Server & Web PWA** — Single Rust server (`matinee-server`) with a Leptos WebAssembly web app, mobile layout, installable PWA, Web Push notifications, and Docker/Nix packaging.
- **Accounts, Requests & Family Mode** — Owner, Adult, Kid, and Guest accounts with passkeys/passwords, profile PINs, per-user watch history and resume points, kid auto-allow rules (ratings, genres, collections), and parent request approval with notifications (**Approve**, **Approve + Follow**, **Deny**, **Approve for 24 h**).
- **Built-in Indexers, Debrid & Downloads** — Native Torznab/Newznab + Cardigann YAML indexer engine, debrid cache ranking, Stremio add-on support, and live qBittorrent download monitoring and scheduling.
- **Calendar & Upcoming Releases** — Day, Week, Month, and Agenda views for upcoming episodes, movies, and live sports, plus private JSON calendar feeds for desktop widgets.
- **Subtitles & Optional Frame Generation** — Built-in subtitle search, download, and speech-aligned sync (`whisper.cpp` with Vulkan), plus optional VapourSynth RIFE motion interpolation in the desktop player.
- **Native Desktop Polish** — Rust + Qt Quick (`cxx-qt`) client with frameless macOS-style window chrome, Global Menu Bar support, single-instance handoff, disk-cached artwork, and idle inhibition during playback.

---

## Installation (Desktop Client)

All release binaries, installers, and `SHA256SUMS.txt` are published on **[GitHub Releases](https://github.com/benwbooth/matinee/releases/latest)**.

### Windows (x64)

- **Installer (`.exe` — Recommended):**
  Download and run `Matinee-<version>-windows-x64-setup.exe` from [Releases](https://github.com/benwbooth/matinee/releases/latest).
  Installs per-user by default (no admin prompt) and bundles Qt 6, `libmpv`, and the Visual C++ runtime.
- **Portable (`.zip`):**
  Download and extract `Matinee-<version>-windows-x64-portable.zip`, then run `Matinee\matinee-desktop.exe`.

### macOS (Apple Silicon & Intel, macOS 13 Ventura+)

- **Homebrew Cask (Recommended):**
  ```bash
  brew tap benwbooth/matinee https://github.com/benwbooth/matinee
  brew install --cask matinee
  ```
  Installs `Matinee.app` into `/Applications`, clears Gatekeeper quarantine automatically, and links `matinee-desktop` onto your `PATH`.
  Upgrade anytime with:
  ```bash
  brew upgrade --cask matinee
  ```
- **Disk Image (`.dmg`):**
  Download `Matinee-<version>-macos-arm64.dmg` (Apple Silicon) or `Matinee-<version>-macos-x86_64.dmg` (Intel) from [Releases](https://github.com/benwbooth/matinee/releases/latest) and drag **Matinee.app** to `/Applications`.
  Because releases are ad-hoc signed (not Apple-notarized), clear the quarantine attribute before first launch:
  ```bash
  xattr -dr com.apple.quarantine /Applications/Matinee.app
  ```

### Linux

#### Flatpak (Live Auto-Updating Repo)
Install directly from Matinee's GitHub Pages Flatpak repository so `flatpak update` keeps Matinee current automatically:
```bash
flatpak install --user https://benwbooth.github.io/matinee/flatpak/matinee.flatpakref
flatpak run io.github.benwbooth.Matinee
```
Or add the remote explicitly:
```bash
flatpak remote-add --user --if-not-exists matinee https://benwbooth.github.io/matinee/flatpak/matinee.flatpakrepo
flatpak install --user matinee io.github.benwbooth.Matinee
```
*Offline bundle:* Download `Matinee-<version>-x86_64.flatpak` from [Releases](https://github.com/benwbooth/matinee/releases/latest) and run `flatpak install --user Matinee-<version>-x86_64.flatpak`.

#### AppImage (x86_64)
Download `Matinee-<version>-x86_64.AppImage` from [Releases](https://github.com/benwbooth/matinee/releases/latest):
```bash
chmod +x Matinee-<version>-x86_64.AppImage
./Matinee-<version>-x86_64.AppImage
```

#### Nix Flake (`x86_64-linux` & `aarch64-linux`)
Run or install directly with Nix:
```bash
# Run desktop app directly
nix run github:benwbooth/matinee#desktop

# Install desktop app into your profile
nix profile install github:benwbooth/matinee#desktop

# Run the server
nix run github:benwbooth/matinee
```

---

## Server Deployment

Build and run the server (including the embedded Leptos WASM web app) with Nix or Docker:

```bash
# Run directly with Nix
MATINEE_LISTEN=0.0.0.0:8797 MATINEE_DB=sqlite:///var/lib/matinee/matinee.db \
  nix run github:benwbooth/matinee -- serve

# Or build a layered container image
nix build github:benwbooth/matinee#docker
docker load < result
```

---

## Building from Source

```bash
# Server + core tests
cargo test -p matinee-core

# Desktop client (Nix dev shell provides Qt 6, libmpv, and VapourSynth)
nix develop .#desktop -c cargo build -p matinee-desktop

# Desktop client on macOS (Homebrew Qt 6 + mpv)
brew install qt mpv pkg-config
QMAKE=$(brew --prefix qt)/bin/qmake MPV_DIR=$(brew --prefix mpv) \
  cargo build --release -p matinee-desktop
```

See [docs/DESIGN.md](docs/DESIGN.md), [docs/FEATURES.md](docs/FEATURES.md), and [crates/desktop/README.md](crates/desktop/README.md) for architecture details and headless testing instructions.

## License

MIT
