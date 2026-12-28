#!/usr/bin/env python3
"""Self-contained end-to-end feature test suite for matinee-desktop.

Exercises CLI flags, headless mode, Home hero + PosterRow vertical scrolling,
sidebar navigation (Movies, Shows, Discover, Downloads, Server Settings),
PosterCard -> TitleView + StreamsPanel, Search field typing, AppMenu open/Escape,
ChromeTitleArea drag, and ChromeButtons window close against an isolated local
mock Matinee HTTP server.
"""
from __future__ import annotations

import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import parse_qs, urlparse

REPO_DIR = Path(__file__).resolve().parent.parent
JS_ERROR_RE = re.compile(
    r"\b(TypeError|ReferenceError|SyntaxError|RangeError|Uncaught\s+Error|Unhandled\s+JS)\b",
    re.IGNORECASE,
)

# 1x1 dark PNG for poster/fanart image requests so Image items load cleanly offline.
TINY_PNG = (
    b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01"
    b"\x08\x02\x00\x00\x00\x90wS\xde\x00\x00\x00\x0cIDATx\x9cc`\x00\x00"
    b"\x00\x02\x00\x01H\xaf\xa4q\x00\x00\x00\x00IEND\xaeB`\x82"
)

# 120-second 8 kHz 8-bit mono silence WAV for real libmpv seeking tests.
TEST_WAV_DURATION = 120
_WAV_DATA_LEN = 8000 * TEST_WAV_DURATION
TEST_WAV_BYTES = (
    struct.pack(
        "<4sI4s4sIHHIIHH4sI",
        b"RIFF",
        36 + _WAV_DATA_LEN,
        b"WAVE",
        b"fmt ",
        16,
        1,
        1,
        8000,
        8000,
        1,
        8,
        b"data",
        _WAV_DATA_LEN,
    )
    + b"\x80" * _WAV_DATA_LEN
)


def resolve_binary() -> str:
    env_bin = os.environ.get("MATINEE_BIN", "").strip()
    if env_bin and Path(env_bin).is_file():
        return env_bin
    launcher = Path.home() / ".local" / "bin" / "matinee-desktop"
    if launcher.exists():
        return str(launcher)
    out_bin = REPO_DIR / "out" / "matinee"
    if out_bin.is_file():
        return str(out_bin)
    raise FileNotFoundError("matinee-desktop binary not found in ~/.local/bin/matinee-desktop or out/matinee")


def make_card(
    cid: int,
    title: str,
    kind: str = "movie",
    year: int = 2024,
    rating: float = 8.4,
    position: int = 0,
) -> dict[str, Any]:
    return {
        "id": cid,
        "title": title,
        "kind": kind,
        "year": year,
        "rating": rating,
        "certification": "PG-13" if kind == "movie" else "TV-MA",
        "subtitle": "Sci-Fi" if kind == "movie" else "S01E02",
        "poster": f"/api/img/{cid}/poster.png",
        "fanart": f"/api/img/{cid}/fanart.png",
        "playable": True,
        "position": position,
        "duration": 7200,
        "locked": False,
        "on_disk": True,
    }


MOCK_MOVIES = [
    make_card(101, "Dune: Part Two", "movie", 2024, 8.6, position=1200),
    make_card(102, "Arrival", "movie", 2016, 7.9),
    make_card(103, "Blade Runner 2049", "movie", 2017, 8.0),
    make_card(104, "Interstellar", "movie", 2014, 8.7),
    make_card(105, "Ex Machina", "movie", 2015, 7.7),
    make_card(106, "The Martian", "movie", 2015, 8.0),
]

MOCK_SHOWS = [
    make_card(201, "Severance", "series", 2022, 8.7),
    make_card(202, "Andor", "series", 2022, 8.4),
    make_card(203, "Silo", "series", 2023, 8.1),
    make_card(204, "The Expanse", "series", 2015, 8.5),
]


class MockMatineeHandler(BaseHTTPRequestHandler):
    last_discover_ts: float = 0.0

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
        return

    def _send_json(self, payload: Any, status: int = 200) -> None:
        raw = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def _send_png(self) -> None:
        self.send_response(200)
        self.send_header("Content-Type", "image/png")
        self.send_header("Content-Length", str(len(TINY_PNG)))
        self.end_headers()
        self.wfile.write(TINY_PNG)

    def do_GET(self) -> None:  # noqa: N802
        parsed = urlparse(self.path)
        path = parsed.path
        qs = parse_qs(parsed.query)

        if path.startswith("/api/img/"):
            self._send_png()
            return
        if path == "/api/me":
            self._send_json({"id": 1, "username": "ben", "display_name": "Ben", "role": "owner", "private": False})
            return
        if path == "/api/watch/changes":
            self._send_json({"rev": 1})
            return
        if path == "/api/library/home":
            self._send_json(
                [
                    {"key": "continue", "title": "Continue Watching", "items": MOCK_MOVIES[:4]},
                    {"key": "recent", "title": "Recently Added Movies", "items": MOCK_MOVIES},
                    {"key": "shows", "title": "Popular Shows", "items": MOCK_SHOWS},
                    {"key": "scifi", "title": "Sci-Fi Favorites", "items": list(reversed(MOCK_MOVIES))},
                    {"key": "picks", "title": "Staff Picks", "items": MOCK_MOVIES[:4] + MOCK_SHOWS[:2]},
                ]
            )
            return
        if path == "/api/library":
            kind = (qs.get("kind") or [""])[0]
            q = (qs.get("q") or [""])[0].strip().lower()
            if kind == "movie":
                pool = list(MOCK_MOVIES)
            elif kind == "series":
                pool = list(MOCK_SHOWS)
            else:
                pool = list(MOCK_MOVIES) + list(MOCK_SHOWS)
            if q:
                pool = [it for it in pool if q in it["title"].lower()]
            self._send_json({"items": pool, "total": len(pool)})
            return
        if path.startswith("/api/titles/") and path.endswith("/about"):
            self._send_json(
                {
                    "network": "",
                    "makers": [{"name": "Denis Villeneuve", "role": "Director"}],
                    "writers": ["Denis Villeneuve", "Jon Spaihts"],
                    "awards": "",
                    "providers": [],
                    "providers_link": "",
                    "ratings": [],
                    "missing_keys": [],
                    "cast": [{"name": "Timothee Chalamet", "role": "Paul Atreides", "image": ""}],
                }
            )
            return
        if path.startswith("/api/titles/"):
            tid_str = path.rsplit("/", 1)[-1]
            try:
                tid = int(tid_str)
            except ValueError:
                tid = 101
            all_cards = {c["id"]: c for c in MOCK_MOVIES + MOCK_SHOWS}
            card = all_cards.get(tid, MOCK_MOVIES[0])
            self._send_json(
                {
                    "card": card,
                    "overview": "Paul Atreides unites with Chani and the Fremen while seeking revenge against the conspirators.",
                    "genres": ["Sci-Fi", "Adventure"],
                    "runtime": 166,
                    "played": False,
                    "files": [
                        {
                            "id": 501,
                            "present": True,
                            "path": "/media/movies/Dune.Part.Two.2024.2160p.mkv",
                            "size_bytes": 18400000000,
                            "quality": "2160p",
                        }
                    ],
                    "episodes": [],
                }
            )
            return
        if path == "/api/sources":
            self._send_json(
                {
                    "done": True,
                    "hidden": 0,
                    "errors": [],
                    "sources": [
                        {
                            "title": "Dune.Part.Two.2024.2160p.WEB-DL.HDR.DDP5.1",
                            "resolution": 2160,
                            "hdr": ["HDR10"],
                            "source": "WEB-DL",
                            "codec": "HEVC",
                            "audio": "DDP 5.1",
                            "size": 18400000000,
                            "seeders": 142,
                            "cached": True,
                            "indexer": "MockIndexer",
                            "indexer_id": 1,
                            "infohash": "0000000000000000000000000000000000000001",
                            "download": "",
                            "magnet": "magnet:?xt=urn:btih:0000000000000000000000000000000000000001",
                        },
                        {
                            "title": "Dune.Part.Two.2024.1080p.BluRay.x264",
                            "resolution": 1080,
                            "hdr": [],
                            "source": "BluRay",
                            "codec": "H.264",
                            "audio": "DTS 5.1",
                            "size": 9200000000,
                            "seeders": 88,
                            "cached": False,
                            "indexer": "MockIndexer",
                            "indexer_id": 1,
                            "infohash": "0000000000000000000000000000000000000002",
                            "download": "",
                            "magnet": "magnet:?xt=urn:btih:0000000000000000000000000000000000000002",
                        },
                    ],
                }
            )
            return
        if path.startswith("/api/files/") and path.endswith("/info"):
            self._send_json(
                {
                    "width": 3840,
                    "height": 1600,
                    "video_codec": "hevc",
                    "pix_fmt": "yuv420p10le",
                    "hdr": "HDR10",
                    "audio": [{"codec": "eac3", "channels": 6}],
                    "size": 18400000000,
                    "bitrate": 24000000,
                    "release": "Dune.Part.Two.2024.2160p.WEB-DL",
                }
            )
            return
        if path == "/api/discover":
            MockMatineeHandler.last_discover_ts = time.monotonic()
            rows = [
                {
                    "key": "trending",
                    "title": "Trending Now",
                    "items": [
                        {
                            "name": "Project Hail Mary" if i == 0 else f"Trending Title {i}",
                            "title": "Project Hail Mary" if i == 0 else f"Trending Title {i}",
                            "kind": "movie" if i % 2 == 0 else "series",
                            "year": 2026 - (i % 5),
                            "rating": 8.8 - (i % 10) * 0.1,
                            "tmdb_id": 9901 + i,
                            "poster": f"/api/img/{9901 + i}/poster.png",
                            "overview": "A thrilling sci-fi adventure across deep space.",
                            "status": "available" if i % 3 == 0 else "",
                            "on_video": i % 2 == 0,
                        }
                        for i in range(20)
                    ],
                }
            ]
            for r in range(1, 10):
                rows.append(
                    {
                        "key": f"row_{r}",
                        "title": f"Discover Row {r}",
                        "items": [
                            {
                                "name": f"Discover Title {r}-{i}",
                                "title": f"Discover Title {r}-{i}",
                                "kind": "movie" if i % 2 == 0 else "series",
                                "year": 2024,
                                "rating": 8.1,
                                "tmdb_id": 10000 + r * 100 + i,
                                "poster": f"/api/img/{10000 + r * 100 + i}/poster.png",
                                "overview": "Mock discover overview.",
                                "status": "",
                                "on_video": False,
                            }
                            for i in range(20)
                        ],
                    }
                )
            self._send_json(rows)
            return
        if path == "/api/discover/genres":
            self._send_json(["Sci-Fi", "Drama", "Action"])
            return
        if path == "/api/downloads":
            self._send_json({"items": [], "speed_mode": "auto", "dl_speed": 0, "up_speed": 0})
            return
        if path == "/api/downloads/mine":
            self._send_json([])
            return
        if path == "/api/health/vpn":
            self._send_json({"ok": True, "ip": "10.0.0.2", "country": "US"})
            return
        if path == "/api/settings":
            self._send_json(
                [
                    {
                        "key": "library.scan_interval",
                        "label": "Library Scan Interval",
                        "group": "Library",
                        "kind": "number",
                        "value": 60,
                    },
                    {
                        "key": "downloads.auto_import",
                        "label": "Automatic Import",
                        "group": "Downloads",
                        "kind": "bool",
                        "value": True,
                    },
                ]
            )
            return
        if path == "/api/stream/test.wav":
            rng = self.headers.get("Range", "")
            start, end, status = 0, len(TEST_WAV_BYTES) - 1, 200
            if rng.startswith("bytes="):
                part = rng[6:].split(",", 1)[0]
                a, b = part.split("-", 1)
                if a:
                    start = int(a)
                if b:
                    end = int(b)
                end = min(end, len(TEST_WAV_BYTES) - 1)
                status = 206
            chunk = TEST_WAV_BYTES[start : end + 1]
            self.send_response(status)
            self.send_header("Content-Type", "audio/wav")
            self.send_header("Accept-Ranges", "bytes")
            if status == 206:
                self.send_header("Content-Range", f"bytes {start}-{end}/{len(TEST_WAV_BYTES)}")
            self.send_header("Content-Length", str(len(chunk)))
            self.end_headers()
            self.wfile.write(chunk)
            return
        if path == "/api/calendar/feed":
            self._send_json({"url": ""})
            return
        self._send_json({})

    def do_POST(self) -> None:  # noqa: N802
        parsed = urlparse(self.path)
        length = int(self.headers.get("Content-Length", "0") or "0")
        if length > 0:
            self.rfile.read(length)
        if parsed.path == "/api/play":
            self._send_json(
                {
                    "url": "/api/stream/test.wav",
                    "method": "direct",
                    "hls": False,
                    "start": 0,
                    "resume": 0,
                    "duration": TEST_WAV_DURATION,
                    "file_id": 501,
                    "session": "test-seek-session",
                    "title": "Dune: Part Two",
                    "subtitle": "",
                    "subtitles": [],
                }
            )
            return
        self._send_json({"ok": True})

    def do_DELETE(self) -> None:  # noqa: N802
        self._send_json({"ok": True})


def start_mock_server() -> tuple[ThreadingHTTPServer, str]:
    srv = ThreadingHTTPServer(("127.0.0.1", 0), MockMatineeHandler)
    port = srv.server_address[1]
    t = threading.Thread(target=srv.serve_forever, daemon=True)
    t.start()
    return srv, f"http://127.0.0.1:{port}"


def isolated_env(
    td: Path,
    script_path: Path | None = None,
    out_dir: Path | None = None,
    server_url: str | None = None,
) -> dict[str, str]:
    for sub in ("cfg/matinee-desktop", "data", "cache", "state", "crashes"):
        (td / sub).mkdir(parents=True, exist_ok=True)
    # Mark welcome tour as completed so Welcome sheet doesn't block UI interactions.
    settings_path = td / "cfg" / "matinee-desktop" / "settings.json"
    if not settings_path.exists():
        settings_path.write_text(json.dumps({"welcomed": True}))
    env = os.environ.copy()
    for drop_k in ("BENUI_SCREENSHOT", "BENUI_TEST_SCALE", "UIPROBE_SCRIPT", "UIPROBE_OUT"):
        env.pop(drop_k, None)
    env.update(
        {
            "BEN_NO_CRASH_UI": "1",
            "BEN_UI_PERF": "1",
            "BEN_CRASH_DIR": str(td / "crashes"),
            "XDG_CONFIG_HOME": str(td / "cfg"),
            "XDG_DATA_HOME": str(td / "data"),
            "XDG_CACHE_HOME": str(td / "cache"),
            "XDG_STATE_HOME": str(td / "state"),
            "DBUS_SESSION_BUS_ADDRESS": "",
            "BENUI_MULTI_INSTANCE": "1",
            "MATINEE_NO_KEYRING": "1",
        }
    )
    if server_url:
        env["MATINEE_SERVER"] = server_url
        env["MATINEE_TOKEN"] = "test-token"
    if script_path is not None:
        env["UIPROBE_SCRIPT"] = str(script_path)
    if out_dir is not None:
        env["UIPROBE_OUT"] = str(out_dir)
    return env


def run_probe(
    binary: str,
    script_lines: list[str],
    td: Path,
    name: str,
    server_url: str,
    timeout: int = 45,
    extra_env: dict[str, str] | None = None,
) -> tuple[subprocess.CompletedProcess[str], Path, list[str], list[str]]:
    pdir = td / name
    pdir.mkdir(parents=True, exist_ok=True)
    spath = pdir / "probe.txt"
    spath.write_text("\n".join(script_lines) + "\n")
    env = isolated_env(pdir, spath, pdir, server_url=server_url)
    if extra_env:
        env.update(extra_env)
    r = subprocess.run([binary], env=env, capture_output=True, text=True, timeout=timeout)
    crash_dir = pdir / "crashes"
    crashes = [p.name for p in crash_dir.iterdir() if p.is_file()] if crash_dir.exists() else []
    js_errors = [
        line.strip()[:200]
        for line in (r.stderr + "\n" + r.stdout).splitlines()
        if JS_ERROR_RE.search(line)
    ]
    return r, pdir, crashes, js_errors


def load_dump(path: Path) -> dict[str, Any]:
    data = json.loads(path.read_text())
    if not isinstance(data, list) or not data or not isinstance(data[0].get("root"), dict):
        raise AssertionError(f"Invalid dump at {path}")
    return data[0]["root"]


def walk_tree(node: dict[str, Any], path: str = "") -> list[tuple[str, dict[str, Any]]]:
    t = str(node.get("t", "Item"))
    nid = node.get("id")
    seg = f"{t}#{nid}" if nid else t
    cur = f"{path}/{seg}" if path else seg
    out: list[tuple[str, dict[str, Any]]] = [(cur, node)]
    for c in node.get("c", []) or []:
        out.extend(walk_tree(c, cur))
    return out


def center_of(node: dict[str, Any]) -> tuple[int, int]:
    return (
        round(float(node.get("x", 0.0)) + float(node.get("w", 0.0)) * 0.5),
        round(float(node.get("y", 0.0)) + float(node.get("h", 0.0)) * 0.5),
    )


def all_texts(root: dict[str, Any]) -> list[str]:
    out: list[str] = []
    for _, n in walk_tree(root):
        txt = n.get("text")
        if isinstance(txt, str) and txt.strip():
            out.append(txt.strip())
    return out


def find_first(root: dict[str, Any], pred: Any) -> tuple[str, dict[str, Any]] | None:
    for path, node in walk_tree(root):
        if pred(path, node):
            return path, node
    return None


def find_sidebar_item(root: dict[str, Any], label: str) -> tuple[int, int]:
    for path, node in walk_tree(root):
        if "sidebar" in path and str(node.get("text", "")).strip() == label:
            return center_of(node)
    raise AssertionError(f"Sidebar item {label!r} not found in scene tree")


def toolbar_title(root: dict[str, Any]) -> str:
    for path, node in walk_tree(root):
        if "toolbar" in path and node.get("t") == "GLabel" and str(node.get("text", "")).strip():
            return str(node.get("text", "")).strip()
    return ""


def assert_clean(
    label: str,
    r: subprocess.CompletedProcess[str],
    crashes: list[str],
    js_errors: list[str],
    baseline_js: set[str] | None = None,
) -> None:
    if r.returncode != 0:
        raise AssertionError(f"{label}: non-zero exit rc={r.returncode}: {(r.stderr or r.stdout)[-300:]}")
    if crashes:
        raise AssertionError(f"{label}: crash files created: {crashes}")
    new_js = [e for e in js_errors if baseline_js is None or e not in baseline_js]
    if new_js:
        raise AssertionError(f"{label}: new JS errors detected: {new_js[:3]}")


def main() -> int:
    binary = resolve_binary()
    srv, server_url = start_mock_server()
    results: list[tuple[str, bool, str]] = []

    def record(name: str, fn: Any) -> None:
        try:
            detail = fn()
            results.append((name, True, detail or "ok"))
            print(f"  [PASS] {name}: {detail or 'ok'}")
        except Exception as exc:
            results.append((name, False, str(exc)))
            print(f"  [FAIL] {name}: {exc}")

    print(f"Running matinee-desktop feature test suite against {binary}")
    print(f"Mock Matinee server: {server_url}")

    try:
        with tempfile.TemporaryDirectory(prefix="matinee_features_") as tdir:
            td = Path(tdir)

            # 1. CLI --version
            def test_cli_version() -> str:
                r = subprocess.run([binary, "--version"], env=isolated_env(td), capture_output=True, text=True, timeout=15)
                assert r.returncode == 0, f"rc={r.returncode}"
                assert "matinee-desktop 0.1.0" in r.stdout, f"unexpected stdout={r.stdout!r}"
                return r.stdout.strip()

            record("cli_version", test_cli_version)

            # 2. CLI --help
            def test_cli_help() -> str:
                r = subprocess.run([binary, "--help"], env=isolated_env(td), capture_output=True, text=True, timeout=15)
                assert r.returncode == 0, f"rc={r.returncode}"
                assert "matinee-desktop" in r.stdout and "Browse and play your Matinee library" in r.stdout, f"stdout={r.stdout!r}"
                return "help banner verified"

            record("cli_help", test_cli_help)

            # 3. CLI --headless Home workspace
            def test_cli_headless_home() -> str:
                r = subprocess.run(
                    [binary, "--headless", "--size", "120x36"],
                    env=isolated_env(td, server_url=server_url),
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
                assert r.returncode == 0, f"rc={r.returncode}"
                for item in ("Home", "Discover", "Movies", "Shows", "Sports", "Calendar", "History", "Requests", "Downloads", "Server Settings"):
                    assert item in r.stdout, f"missing {item!r} in headless output"
                return "all 10 navigation labels rendered"

            record("cli_headless_home", test_cli_headless_home)

            # 4. CLI --headless click on Movies
            def test_cli_headless_click_movies() -> str:
                r = subprocess.run(
                    [binary, "--headless", "--size", "120x36", "--click", "8,7"],
                    env=isolated_env(td, server_url=server_url),
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
                assert r.returncode == 0, f"rc={r.returncode}"
                assert "Movies" in r.stdout and "titles" in r.stdout, f"unexpected output: {r.stdout[:200]!r}"
                return "headless click navigated to Movies grid"

            record("cli_headless_click_movies", test_cli_headless_click_movies)

            # Discover initial layout coordinates once signed in with mock server
            r0, d0, c0, js0 = run_probe(
                binary,
                ["wait 600", "paint", "dump home_init", "clickables clickables", "quit"],
                td,
                "pass0_discover",
                server_url,
            )
            assert_clean("discover", r0, c0, [], set())
            baseline_js = set(js0)
            init_root = load_dump(d0 / "home_init.json")

            # 5. Home view hero + PosterRow vertical scroll
            def test_home_hero_and_scroll() -> str:
                texts = all_texts(init_root)
                assert any("Dune: Part Two" in t for t in texts), f"hero title missing; texts={texts[:20]}"
                poster_rows = [p for p, n in walk_tree(init_root) if n.get("t") == "PosterRow"]
                assert len(poster_rows) >= 2, f"expected >=2 PosterRows, found {len(poster_rows)}"

                lv_hit = find_first(init_root, lambda p, n: "HomeView" in p and n.get("t") == "ListView")
                assert lv_hit is not None, "HomeView ListView not found"
                _, lv_node = lv_hit
                lx, ly = center_of(lv_node)
                y0 = float(lv_node.get("contentY", 0.0))

                r, d, c, js = run_probe(
                    binary,
                    [
                        "wait 600",
                        "paint",
                        "dump before_scroll",
                        f"wheel {lx} {ly} -240",
                        "wait 150",
                        f"wheel {lx} {ly} -240",
                        "wait 300",
                        "paint",
                        "dump after_scroll",
                        "quit",
                    ],
                    td,
                    "pass_home_scroll",
                    server_url,
                )
                assert_clean("home_scroll", r, c, js, baseline_js)
                after_root = load_dump(d / "after_scroll.json")
                lv_after = find_first(after_root, lambda p, n: "HomeView" in p and n.get("t") == "ListView")
                assert lv_after is not None, "HomeView ListView missing after scroll"
                y1 = float(lv_after[1].get("contentY", 0.0))
                assert y1 > y0, f"expected ListView contentY to increase on wheel scroll (before={y0}, after={y1})"
                return f"hero visible, {len(poster_rows)} PosterRows, contentY {y0:.1f} -> {y1:.1f}"

            record("home_hero_and_scroll", test_home_hero_and_scroll)

            # 6. Sidebar navigation: Movies, Shows, Discover, Downloads, Server Settings
            def test_sidebar_navigation() -> str:
                targets = [
                    ("Movies", "Movies", "Dune: Part Two"),
                    ("Shows", "Shows", "Severance"),
                    ("Discover", "Discover", "Trending Now"),
                    ("Downloads", "Downloads", "Downloads"),
                    ("Server Settings", "Server Settings", "Library Scan Interval"),
                ]
                coords = {label: find_sidebar_item(init_root, label) for label, _, _ in targets}
                lines = ["wait 600", "paint"]
                for label, _, _ in targets:
                    x, y = coords[label]
                    tag = label.lower().replace(" ", "_")
                    lines.extend([f"click {x} {y}", "wait 400", "paint", f"dump nav_{tag}"])
                lines.append("quit")

                r, d, c, js = run_probe(binary, lines, td, "pass_sidebar_nav", server_url)
                assert_clean("sidebar_nav", r, c, js, baseline_js)

                verified: list[str] = []
                for label, expected_title, expected_text in targets:
                    tag = label.lower().replace(" ", "_")
                    root = load_dump(d / f"nav_{tag}.json")
                    tb = toolbar_title(root)
                    assert tb == expected_title, f"{label}: toolbar title={tb!r}, expected {expected_title!r}"
                    txts = all_texts(root)
                    assert any(expected_text in t for t in txts), f"{label}: expected text {expected_text!r} not found in {txts[:30]}"
                    verified.append(label)
                return f"activated all {len(verified)} views: {', '.join(verified)}"

            record("sidebar_navigation", test_sidebar_navigation)

            # 7. Clicking a PosterCard -> TitleView + StreamsPanel
            def test_poster_card_to_title_and_streams() -> str:
                mx, my = find_sidebar_item(init_root, "Movies")
                r1, d1, c1, js1 = run_probe(
                    binary,
                    ["wait 600", f"click {mx} {my}", "wait 400", "paint", "dump movies_view", "quit"],
                    td,
                    "pass_movies_find_card",
                    server_url,
                )
                assert_clean("movies_find_card", r1, c1, js1, baseline_js)
                mroot = load_dump(d1 / "movies_view.json")
                card_hit = find_first(mroot, lambda p, n: n.get("t") == "PosterCard" and float(n.get("w", 0)) > 20)
                assert card_hit is not None, "No visible PosterCard found in Movies view"
                cx, cy = center_of(card_hit[1])

                r2, d2, c2, js2 = run_probe(
                    binary,
                    [
                        "wait 600",
                        f"click {mx} {my}",
                        "wait 400",
                        f"click {cx} {cy}",
                        "wait 500",
                        "paint",
                        "dump title_view",
                        "quit",
                    ],
                    td,
                    "pass_title_view",
                    server_url,
                )
                assert_clean("title_view", r2, c2, js2, baseline_js)
                troot = load_dump(d2 / "title_view.json")
                tv_node = find_first(troot, lambda p, n: n.get("t") == "TitleView")
                sp_node = find_first(troot, lambda p, n: n.get("t") == "StreamsPanel")
                assert tv_node is not None, "TitleView did not open after clicking PosterCard"
                assert sp_node is not None, "StreamsPanel not visible in TitleView"
                txts = all_texts(troot)
                assert any("Paul Atreides" in t or "Dune: Part Two" in t for t in txts), f"TitleView details missing: {txts[:30]}"
                return "PosterCard opened TitleView with StreamsPanel visible"

            record("poster_card_title_and_streams", test_poster_card_to_title_and_streams)

            # 8. Search field typing
            def test_search_typing() -> str:
                search_hit = find_first(init_root, lambda p, n: "toolbar" in p and n.get("t") == "GField")
                assert search_hit is not None, "Toolbar search GField not found"
                sx, sy = center_of(search_hit[1])

                r, d, c, js = run_probe(
                    binary,
                    [
                        "wait 600",
                        f"click {sx} {sy}",
                        "wait 80",
                        "type Dune",
                        "wait 500",
                        "paint",
                        "dump search_after",
                        "key Escape",
                        "wait 150",
                        "paint",
                        "dump search_cleared",
                        "quit",
                    ],
                    td,
                    "pass_search",
                    server_url,
                )
                assert_clean("search_typing", r, c, js, baseline_js)
                sroot = load_dump(d / "search_after.json")
                tb = toolbar_title(sroot)
                assert tb == "Search", f"expected toolbar title 'Search' after typing, got {tb!r}"
                sfield = find_first(sroot, lambda p, n: "toolbar" in p and n.get("t") == "GField")
                assert sfield is not None and "Dune" in str(sfield[1].get("text", "")), f"search text not updated: {sfield}"
                stxts = all_texts(sroot)
                assert any("1 title" in t for t in stxts) and any("Dune: Part Two" in t for t in stxts), f"search results did not filter to Dune: {stxts[:25]}"
                return "typed 'Dune' -> switched to Search view, filtered to 1 title"

            record("search_field_typing", test_search_typing)

            # 9. AppMenu open + verify items + Escape
            def test_app_menu() -> str:
                # Look for MacMenuButton first, or matinee's toolbar Menu GButton
                btn_hit = find_first(init_root, lambda p, n: "MacMenuButton" in str(n.get("t", "")))
                if btn_hit is None:
                    # Find rightmost GButton in toolbar (Menu button)
                    toolbar_btns = [
                        (p, n)
                        for p, n in walk_tree(init_root)
                        if "toolbar" in p and n.get("t") == "GButton" and float(n.get("w", 0)) > 8
                    ]
                    assert toolbar_btns, "No toolbar GButton found for AppMenu"
                    toolbar_btns.sort(key=lambda pair: float(pair[1].get("x", 0.0)), reverse=True)
                    btn_hit = toolbar_btns[0]
                bx, by = center_of(btn_hit[1])

                r, d, c, js = run_probe(
                    binary,
                    [
                        "wait 600",
                        f"click {bx} {by}",
                        "wait 120",
                        "paint",
                        "dump menu_open",
                        "key Escape",
                        "wait 100",
                        "paint",
                        "dump menu_closed",
                        "quit",
                    ],
                    td,
                    "pass_app_menu",
                    server_url,
                )
                assert_clean("app_menu", r, c, js, baseline_js)
                mopen = load_dump(d / "menu_open.json")
                mclosed = load_dump(d / "menu_closed.json")
                open_items = [n for _, n in walk_tree(mopen) if "MenuItem" in str(n.get("t", ""))]
                closed_items = [n for _, n in walk_tree(mclosed) if "MenuItem" in str(n.get("t", ""))]
                assert len(open_items) >= 3, f"expected >=3 menu items when open, found {len(open_items)}"
                assert len(closed_items) == 0, f"expected menu to close on Escape, still {len(closed_items)} items visible"
                return f"opened AppMenu ({len(open_items)} items), Escape closed cleanly"

            record("app_menu_open_and_escape", test_app_menu)

            # 10. Titlebar drag (ChromeTitleArea down + move + up)
            def test_titlebar_drag() -> str:
                ta_hit = find_first(init_root, lambda p, n: "ChromeTitleArea" in str(n.get("t", "")))
                assert ta_hit is not None, "ChromeTitleArea not found"
                tx, ty = center_of(ta_hit[1])
                r, _, c, js = run_probe(
                    binary,
                    [
                        "wait 300",
                        f"down {tx} {ty}",
                        "wait 30",
                        f"move {tx + 60} {ty + 25}",
                        "wait 30",
                        f"up {tx + 60} {ty + 25}",
                        "wait 60",
                        "paint",
                        "quit",
                    ],
                    td,
                    "pass_titlebar_drag",
                    server_url,
                )
                assert_clean("titlebar_drag", r, c, js, baseline_js)
                return f"dragged ChromeTitleArea ({tx},{ty}) -> ({tx + 60},{ty + 25})"

            record("titlebar_drag", test_titlebar_drag)

            # 11. Window close (ChromeButtons rightmost close button)
            def test_window_close() -> str:
                cb_hit = find_first(init_root, lambda p, n: "ChromeButtons" in str(n.get("t", "")))
                assert cb_hit is not None, "ChromeButtons not found"
                cb_path, cb_node = cb_hit
                best_x = -1.0
                best_pt = None
                for sp, sn in walk_tree(cb_node, cb_path)[1:]:
                    st = str(sn.get("t", ""))
                    sw, sh = float(sn.get("w", 0)), float(sn.get("h", 0))
                    sx = float(sn.get("x", 0))
                    if sw >= 6.0 and sh >= 6.0 and any(k in st for k in ("Button", "MouseArea", "Rectangle")):
                        if sx + sw > best_x:
                            best_x = sx + sw
                            best_pt = center_of(sn)
                assert best_pt is not None, "Close button inside ChromeButtons not found"
                cx, cy = best_pt
                r, _, c, js = run_probe(
                    binary,
                    ["wait 300", f"click {cx} {cy}", "wait 120", "quit"],
                    td,
                    "pass_window_close",
                    server_url,
                )
                assert_clean("window_close", r, c, js, baseline_js)
                return f"clicked ChromeButtons close at ({cx},{cy}), clean exit rc=0"

            record("window_close", test_window_close)

            # 12. Fullscreen toggle via Ctrl+Shift+F (Window.FullScreen <-> Window.Windowed)
            def test_fullscreen_toggle() -> str:
                r, d, c, js = run_probe(
                    binary,
                    [
                        "wait 400",
                        "paint",
                        "dump fs_init",
                        "key F ctrl+shift",
                        "wait 150",
                        "paint",
                        "dump fs_on",
                        "key F ctrl+shift",
                        "wait 150",
                        "paint",
                        "dump fs_off",
                        "quit",
                    ],
                    td,
                    "pass_fullscreen",
                    server_url,
                )
                assert_clean("fullscreen_toggle", r, c, js, baseline_js)
                v_init = json.loads((d / "fs_init.json").read_text())[0].get("visibility")
                v_on = json.loads((d / "fs_on.json").read_text())[0].get("visibility")
                v_off = json.loads((d / "fs_off.json").read_text())[0].get("visibility")
                assert v_init == 2, f"expected initial visibility=2 (Windowed), got {v_init}"
                assert v_on == 5, f"expected fullscreen visibility=5 (FullScreen), got {v_on}"
                assert v_off == 2, f"expected restored visibility=2 (Windowed), got {v_off}"
                return f"visibility transitioned {v_init} -> {v_on} (FullScreen) -> {v_off} (Windowed)"

            record("fullscreen_toggle", test_fullscreen_toggle)

            # 13. Discover pane load speed (10 rows x 20 items = 200 cards)
            def test_discover_load_speed() -> str:
                dx, dy = find_sidebar_item(init_root, "Discover")
                MockMatineeHandler.last_discover_ts = 0.0
                r, _, c, js = run_probe(
                    binary,
                    [
                        "wait 400",
                        "paint",
                        f"click {dx} {dy}",
                        "wait 200",
                        "paint",
                        "quit",
                    ],
                    td,
                    "pass_discover_speed",
                    server_url,
                )
                done_ts = time.monotonic()
                assert_clean("discover_load_speed", r, c, js, baseline_js)
                assert MockMatineeHandler.last_discover_ts > 0.0, "/api/discover was never requested"
                # Elapsed from /api/discover response to painted frame + quit (minus 200ms probe wait)
                discover_ms = max(0.0, (done_ts - MockMatineeHandler.last_discover_ts) * 1000.0 - 200.0)
                assert discover_ms < 750.0, f"Discover 10x20 load too slow: {discover_ms:.0f}ms (budget < 750ms)"
                return f"10 rows x 20 items rendered in {discover_ms:.0f}ms (budget < 750ms)"

            record("discover_load_speed", test_discover_load_speed)

            # 14. Player seeking (click-to-seek, drag-to-seek, Left/Right, J/L, Shift+Left/Right, 0-9)
            def test_player_seeking() -> str:
                def parse_clock(s: str) -> int:
                    parts = [int(x) for x in s.strip().split(":")]
                    return parts[0] * 60 + parts[1] if len(parts) == 2 else parts[0] * 3600 + parts[1] * 60 + parts[2]

                def elapsed_sec(root: dict[str, Any]) -> int:
                    for p, n in walk_tree(root):
                        if "Row#seekRow/GLabel" in p and n.get("text") and not str(n.get("text")).startswith("−"):
                            return parse_clock(str(n["text"]))
                    raise AssertionError("elapsed GLabel not found in PlayerView seekRow")

                play_env = {
                    "MATINEE_PLAYER_AO": "null",
                    "MATINEE_TEST": 'play={"title_id":101};wait=999',
                }
                r0, d0, c0, js0 = run_probe(
                    binary,
                    ["wait 2200", "paint", "dump p_init", "quit"],
                    td,
                    "pass_seek_discover",
                    server_url,
                    extra_env=play_env,
                )
                assert_clean("player_seeking_discover", r0, c0, js0, baseline_js)
                p_init = load_dump(d0 / "p_init.json")
                seek_hit = find_first(p_init, lambda p, n: "Row#seekRow" in p and n.get("t") == "GSlider")
                assert seek_hit is not None, "GSlider inside PlayerView seekRow not found"
                sn = seek_hit[1]
                sx50 = round(float(sn["x"]) + float(sn["w"]) * 0.50)
                sx75 = round(float(sn["x"]) + float(sn["w"]) * 0.75)
                sy = round(float(sn["y"]) + float(sn["h"]) * 0.50)

                r, d, c, js = run_probe(
                    binary,
                    [
                        "wait 2200",
                        "paint",
                        "dump s0_start",
                        f"click {sx50} {sy}",
                        "wait 500",
                        "paint",
                        "dump s1_click50",
                        f"press {sx50} {sy}",
                        f"move {sx75} {sy}",
                        "paint",
                        "dump s2a_drag_preview",
                        f"release {sx75} {sy}",
                        "wait 500",
                        "paint",
                        "dump s2b_drag75",
                        "key 2",
                        "wait 500",
                        "paint",
                        "dump s3_key2",
                        "key Right shift",
                        "wait 500",
                        "paint",
                        "dump s4_shift_right",
                        "key Left shift",
                        "wait 500",
                        "paint",
                        "dump s5_shift_left",
                        "key Right",
                        "wait 500",
                        "paint",
                        "dump s6_right",
                        "key l",
                        "wait 500",
                        "paint",
                        "dump s7_key_l",
                        "key Left",
                        "wait 500",
                        "paint",
                        "dump s8_left",
                        "key j",
                        "wait 500",
                        "paint",
                        "dump s9_key_j",
                        "quit",
                    ],
                    td,
                    "pass_player_seeking",
                    server_url,
                    extra_env=play_env,
                )
                assert_clean("player_seeking", r, c, js, baseline_js)

                t = {
                    k: elapsed_sec(load_dump(d / f"{k}.json"))
                    for k in (
                        "s0_start",
                        "s1_click50",
                        "s2a_drag_preview",
                        "s2b_drag75",
                        "s3_key2",
                        "s4_shift_right",
                        "s5_shift_left",
                        "s6_right",
                        "s7_key_l",
                        "s8_left",
                        "s9_key_j",
                    )
                }
                assert 55 <= t["s1_click50"] <= 65, f"click 50% expected ~60s, got {t}"
                assert 85 <= t["s2a_drag_preview"] <= 95, f"drag 75% preview expected ~90s, got {t}"
                assert 85 <= t["s2b_drag75"] <= 95, f"drag 75% release expected ~90s, got {t}"
                assert 20 <= t["s3_key2"] <= 28, f"key 2 (20%) expected ~24s, got {t}"
                assert 24 <= (t["s4_shift_right"] - t["s3_key2"]) <= 36, f"Shift+Right expected +30s, got {t}"
                assert -36 <= (t["s5_shift_left"] - t["s4_shift_right"]) <= -24, f"Shift+Left expected -30s, got {t}"
                assert 6 <= (t["s6_right"] - t["s5_shift_left"]) <= 15, f"Right expected +10s, got {t}"
                assert 6 <= (t["s7_key_l"] - t["s6_right"]) <= 15, f"L expected +10s, got {t}"
                assert -15 <= (t["s8_left"] - t["s7_key_l"]) <= -6, f"Left expected -10s, got {t}"
                assert -15 <= (t["s9_key_j"] - t["s8_left"]) <= -6, f"J expected -10s, got {t}"
                return (
                    f"click50={t['s1_click50']}s, drag75={t['s2b_drag75']}s, key2={t['s3_key2']}s, "
                    f"Shift+R={t['s4_shift_right']}s, Shift+L={t['s5_shift_left']}s, "
                    f"R={t['s6_right']}s, L={t['s7_key_l']}s, Left={t['s8_left']}s, J={t['s9_key_j']}s"
                )

            record("player_seeking", test_player_seeking)

            # 15. Player window drag (video + top bar drag moves window without toggling pause; normal click toggles pause)
            def test_player_window_drag() -> str:
                def parse_clock(s: str) -> int:
                    parts = [int(x) for x in s.strip().split(":")]
                    return parts[0] * 60 + parts[1] if len(parts) == 2 else parts[0] * 3600 + parts[1] * 60 + parts[2]

                def elapsed_sec(root: dict[str, Any]) -> int:
                    for p, n in walk_tree(root):
                        if "Row#seekRow/GLabel" in p and n.get("text") and not str(n.get("text")).startswith("−"):
                            return parse_clock(str(n["text"]))
                    raise AssertionError("elapsed GLabel not found in PlayerView seekRow")

                play_env = {
                    "MATINEE_PLAYER_AO": "null",
                    "MATINEE_TEST": 'play={"title_id":101};wait=999',
                }
                r, d, c, js = run_probe(
                    binary,
                    [
                        "wait 2200",
                        "paint",
                        "dump d0_before_drag",
                        # Drag on video area -> triggers DragHandler / startSystemMove, must NOT pause playback
                        "press 640 300",
                        "wait 30",
                        "move 700 340",
                        "wait 30",
                        "release 700 340",
                        "wait 1800",
                        "paint",
                        "dump d1_after_video_drag",
                        # Drag on top bar -> triggers DragHandler / startSystemMove, must NOT pause playback
                        "press 640 40",
                        "wait 30",
                        "move 700 70",
                        "wait 30",
                        "release 700 70",
                        "wait 1800",
                        "paint",
                        "dump d2_after_topbar_drag",
                        # Normal click on video area -> MUST togglePause (playing -> paused)
                        "click 640 300",
                        "wait 300",
                        "paint",
                        "dump d3_after_click_pause",
                        "wait 1800",
                        "paint",
                        "dump d4_still_paused",
                        # Second normal click on video area -> MUST togglePause (paused -> playing)
                        "click 640 300",
                        "wait 1800",
                        "paint",
                        "dump d5_after_click_resume",
                        "quit",
                    ],
                    td,
                    "pass_player_window_drag",
                    server_url,
                    extra_env=play_env,
                )
                assert_clean("player_window_drag", r, c, js, baseline_js)

                t0 = elapsed_sec(load_dump(d / "d0_before_drag.json"))
                t1 = elapsed_sec(load_dump(d / "d1_after_video_drag.json"))
                t2 = elapsed_sec(load_dump(d / "d2_after_topbar_drag.json"))
                t3 = elapsed_sec(load_dump(d / "d3_after_click_pause.json"))
                t4 = elapsed_sec(load_dump(d / "d4_still_paused.json"))
                t5 = elapsed_sec(load_dump(d / "d5_after_click_resume.json"))
                assert t1 > t0, f"video drag paused playback! elapsed stayed {t0}s -> {t1}s"
                assert t2 > t1, f"top bar drag paused playback! elapsed stayed {t1}s -> {t2}s"
                assert t4 == t3, f"normal click on video did NOT pause playback! elapsed moved {t3}s -> {t4}s"
                assert t5 > t4, f"second click on video did NOT resume playback! elapsed stayed {t4}s -> {t5}s"
                return (
                    f"elapsed: start={t0}s -> video_drag={t1}s -> topbar_drag={t2}s "
                    f"-> click_pause={t3}s..{t4}s -> click_resume={t5}s"
                )

            record("player_window_drag", test_player_window_drag)

    finally:
        srv.shutdown()
        srv.server_close()

    passed = sum(1 for _, ok, _ in results if ok)
    total = len(results)
    print(f"\nSummary: {passed}/{total} feature tests passed")
    return 0 if passed == total else 1


if __name__ == "__main__":
    sys.exit(main())
