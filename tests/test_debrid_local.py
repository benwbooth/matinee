"""Run with MATINEE_SERVER_BIN pointing to a local build. Uses only loopback."""
import contextlib
import http.server
import json
import os
from pathlib import Path
import secrets
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
import urllib.request

VIDEO = b"local fixture" * 100
LARGE = 5_000_000_123


class Provider(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        route = self.path.split("?")[0]
        base = f"http://127.0.0.1:{self.server.server_port}"
        if route == "/transfer/list":
            response = {"transfers": [
                {"id": "large", "status": "finished", "folder_id": "large"},
                {"id": "small", "status": "finished", "file_id": "small"},
            ]}
        elif route == "/folder/list":
            response = {"content": [{"id": "1", "type": "file", "name": "large.mkv",
                                     "size": LARGE, "link": base + "/never"}]}
        elif route == "/item/details":
            response = {"name": "small.mkv", "size": len(VIDEO), "link": base + "/video"}
        elif route == "/fresh":
            self.send_response(200)
            self.send_header("Content-Length", str(len(VIDEO)))
            self.end_headers()
            self.wfile.write(VIDEO)
            return
        elif route == "/video":
            assert self.headers.get("Range") == "bytes=10-"
            self.send_response(206)
            self.send_header("Content-Range", f"bytes 10-{len(VIDEO)-1}/{len(VIDEO)}")
            self.send_header("Content-Length", str(len(VIDEO)-10))
            self.end_headers()
            self.wfile.write(VIDEO[10:])
            return
        else:
            self.send_error(404)
            return
        data = json.dumps({"status": "success", **response}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def check_episode_files(db, url, cookie):
    db.execute("""INSERT INTO titles
        (id, kind, title, sort_title, added_at, updated_at, source, source_id, monitored)
        VALUES (277, 'series', 'Fixture', 'Fixture', datetime('now'), datetime('now'), 'sonarr', 277, 1)""")
    db.executemany("""INSERT INTO episodes (id, title_id, season, number, source_id, monitored)
        VALUES (?, 277, 1, ?, ?, 1)""", [(8180 + n, n, n) for n in range(1, 6)])
    db.executemany("""INSERT INTO media_files (title_id, episode_id, path, present, size, added_at)
        VALUES (277, ?, ?, ?, ?, datetime('now'))""",
        [(8183, "three.mkv", 1, 10), (8181, "one.mkv", 1, 10), (8182, "two.mkv", 1, 10),
         (8181, "old.mkv", 0, 20), (8184, "removed.mkv", 0, 10), (8182, "zzz-small.mkv", 1, 1)])
    probe = {"streams": [{"codec_type": "video", "width": 3840, "height": 2160, "codec_name": "hevc"},
                         {"codec_type": "audio", "codec_name": "eac3", "channels": 6}]}
    db.execute("UPDATE media_files SET probe = ? WHERE path = 'one.mkv'", (json.dumps(probe),))
    db.commit()
    req = urllib.request.Request(url + "/api/titles/277", headers={"Cookie": cookie})
    with urllib.request.urlopen(req, timeout=3) as response:
        detail = json.load(response)
    assert len(detail["files"]) == 6
    paths = [(e.get("file") or {}).get("path") for e in detail["episodes"]]
    assert paths == ["one.mkv", "two.mkv", "three.mkv", "removed.mkv", None], paths
    file_id = detail["episodes"][0]["file"]["id"]
    req = urllib.request.Request(f"{url}/api/files/{file_id}/info", headers={"Cookie": cookie})
    with urllib.request.urlopen(req, timeout=3) as response:
        info = json.load(response)
    assert (info["width"], info["height"], info["video_codec"]) == (3840, 2160, "hevc")
    assert info["audio"][0]["channels"] == 6


def check(server, root, url, provider_url):
    def request(route, data, method, cookie=""):
        req = urllib.request.Request(url + route, json.dumps(data).encode(),
                                     {"Content-Type": "application/json", "Cookie": cookie},
                                     method=method)
        return urllib.request.urlopen(req, timeout=3)

    for _ in range(100):
        assert server.poll() is None
        try:
            with urllib.request.urlopen(url + "/healthz", timeout=1):
                break
        except OSError:
            time.sleep(.1)
    with request("/api/setup", {"username": "fixture", "display_name": "Fixture",
                               "password": secrets.token_hex(16)}, "POST") as response:
        cookie = response.headers["Set-Cookie"].split(";")[0]
    with request("/api/settings", {"premiumize.api_key": "fixture",
                                   "downloads.min_file_mb": 0, "downloads.debrid_parallel": 1}, "PATCH", cookie):
        pass
    (root / "small.mkv.part").write_bytes(VIDEO[:10])
    with contextlib.closing(sqlite3.connect(root / "local.db")) as db:
        check_episode_files(db, url, cookie)
        db.executemany("""INSERT INTO debrid_downloads
            (provider, transfer_id, name, src, dest, cloud_only, state, created_at)
            VALUES ('premiumize', ?, ?, 'fixture', ?, ?, 'cloud', datetime('now'))""",
            [(name, name, str(root), int(name == "large")) for name in ("small", "large")])
        db.commit()
        for _ in range(100):
            assert server.poll() is None
            rows = db.execute("SELECT name,state,total_bytes,done_bytes,error FROM debrid_downloads ORDER BY name").fetchall()
            if rows[1][1] in ("completed", "failed"):
                break
            time.sleep(.1)
        assert rows == [("large", "in_cloud", LARGE, 0, None),
                        ("small", "completed", len(VIDEO), len(VIDEO), None)], rows
        assert (root / "small.mkv").read_bytes() == VIDEO
        assert not (root / "small.mkv.part").exists()

        # A completed worker must release the single slot. A file without a
        # declared size should record the actual length after the transfer.
        files = [{"path": "../season/episode.mkv", "size": 0, "link": provider_url + "/fresh"}]
        db.execute("""INSERT INTO debrid_downloads
            (provider, name, src, dest, state, files, created_at)
            VALUES ('premiumize', 'next', 'fixture', ?, 'downloading', ?, datetime('now'))""",
            (str(root / "downloads"), json.dumps(files)))
        db.commit()
        for _ in range(100):
            assert server.poll() is None
            row = db.execute("SELECT state,total_bytes,done_bytes FROM debrid_downloads WHERE name='next'").fetchone()
            if row[0] in ("completed", "failed"):
                break
            time.sleep(.1)
        assert row == ("completed", len(VIDEO), len(VIDEO)), row
        assert (root / "downloads/season/episode.mkv").read_bytes() == VIDEO


def test_local_provider():
    with tempfile.TemporaryDirectory() as tmp, http.server.ThreadingHTTPServer(("127.0.0.1", 0), Provider) as provider:
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        root = Path(tmp)
        # Seed the definition directories so startup skips external indexer sync.
        for name, count in (("definitions", 1), ("definitions-jackett", 10)):
            (root / name).mkdir()
            for i in range(count):
                (root / name / str(i)).touch()
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            listen = f"127.0.0.1:{sock.getsockname()[1]}"
        env = dict(HOME=tmp, MATINEE_NO_TASKS="1", PATH=os.environ["PATH"], BEN_NO_CRASH_UI="1",
                   MATINEE_LISTEN=listen, MATINEE_DB=f"sqlite://{root}/local.db",
                   MATINEE_DATA_DIR=tmp, MATINEE_RAM_DIR=str(root / "ram"),
                   MATINEE_MIGRATIONS_DIR=str(Path(__file__).resolve().parents[1] / "migrations"),
                   MATINEE_DEBRID_TICK_MS="100",
                   MATINEE_PREMIUMIZE_URL=f"http://127.0.0.1:{provider.server_port}")
        with subprocess.Popen([str(Path(os.environ["MATINEE_SERVER_BIN"]).resolve()), "serve"],
                              cwd=tmp, env=env) as server:
            try:
                check(server, root, "http://" + listen, env["MATINEE_PREMIUMIZE_URL"])
            finally:
                server.terminate()
                provider.shutdown()


if __name__ == "__main__":
    test_local_provider()
