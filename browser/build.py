"""Build Matinee Web from the desktop QML, BenUI and BenLang browser controller."""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
QML = ROOT / "qml"
OUT = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "web"
OUT.mkdir(exist_ok=True, parents=True)


def tool(name, glob):
    found = os.environ.get(name.upper().replace("-", "_")) or shutil.which(name)
    if found:
        return found
    return str(next(Path("/nix/store").glob(glob)))


def qml(name):
    return (QML / (name + ".qml")).read_text()


def extract(pattern, text):
    match = re.search(pattern, text, re.DOTALL)
    if not match:
        raise ValueError("Desktop schema changed: " + pattern)
    return match[1]


def desktop(tmp):
    nav = re.findall(
        r'{ id: "(\w+)", text: "([^"]+)", icon: "([^"]+)", tip: "([^"]+)"(, owner: true)?',
        qml("Main"),
    )
    sign = qml("SignInSheet")
    fields = re.findall(
        r'GLabel \{ [^\n]*?text: "([^"]+)";[^\n]*\}\s+GField \{\s*id: (\w+)', sign
    )
    if len(nav) != 10 or len(fields) != 5:
        raise ValueError((nav, fields))
    model = {
        "badge": extract(r'id: downloaded.*?text: "([^"]+)"', qml("EpisodeRow")),
        "navigation": [[n, t] for n, t, *_ in nav],
        "fields": [[n, t] for t, n in fields if n != "server"],
        "login_title": extract(r'title: setup \? "[^"]+" : "([^"]+)"', sign),
        "login_button": extract(r'text: si.setup \? "[^"]+" : "([^"]+)"', sign),
    }
    (tmp / "desktop.ben").write_text(
        "".join(
            "pub const "
            + k
            + (": Array[Array[String]]" if isinstance(v, list) else ": String")
            + " = "
            + json.dumps(v, ensure_ascii=False)
            + "\n"
            for k, v in model.items()
        )
    )
    # Reuse the pure QML expressions verbatim, without executing QML at runtime.
    js = (
        "export const navigation = "
        + json.dumps(
            {
                n: {"icon": i, "tip": tip, "owner": bool(owner)}
                for n, _, i, tip, owner in nav
            }
        )
        + ";\n"
    )
    for source, func in [
        ("App", "size"),
        ("App", "duration"),
        ("App", "episodeCode"),
        ("StreamsPanel", "ref"),
        ("StreamsPanel", "quality"),
        ("ServerSettingsView", "retired"),
        ("ServerSettingsView", "isAdvanced"),
    ]:
        end = r"[^\n]+\}" if func in ("episodeCode", "ref") else r".*?\n    \}"
        js += (
            "export "
            + extract(r"    (function " + func + r"\(" + end + ")", qml(source))
            + "\n"
        )
    for source, prop, arg in [
        ("HomeView", "featured", "rows"),
        ("TitleView", "upNextEpisode", "detail,isShow"),
    ]:
        js += (
            "export function "
            + prop
            + "("
            + arg
            + ") {"
            + extract(
                r"readonly property var " + prop + r": \{(.*?)\n    \}", qml(source)
            )
            + "\n}\n"
        )
    row = qml("EpisodeRow")
    js += (
        "export function playable(ep) {return "
        + extract(r"property bool playable: ([^\n]+)", row)
        + "}\n"
    )
    tips = re.findall(r"^ +tip: (.+)$", row, re.MULTILINE)
    if len(tips) != 6:
        raise ValueError("Episode control definitions changed")
    js += (
        "export function episodeTips(ep){const r={ep,playable:playable(ep),frac:ep.runtime>0?ep.position/(60*ep.runtime):0};return {"
        + ",".join(
            k + ":" + v
            for k, v in zip(
                ["mark", "restart", "play", "find", "manage", "stream"], tips
            )
        )
        + "}}\n"
    )
    (tmp / "desktop.js").write_text(js)
    colors = re.findall(
        r'readonly property color (\w+): "(#[\da-fA-F]+)"', qml("Theme")
    )
    return ":root{" + "".join("--" + k + ":" + v + ";" for k, v in colors) + "}\n"


def build(tmp):
    colors = desktop(tmp)
    ben = shutil.which("ben") or str(Path.home() / ".local/bin/ben")

    def run(*args):
        subprocess.run(args, cwd=tmp, check=True)

    for name in ["shell.ben", "app.ben"]:
        shutil.copy(HERE / name, tmp / name)
    run(ben, "lang", "build", "shell.ben", "shell")
    page = subprocess.check_output([tmp / "shell"], cwd=tmp, text=True)
    body = extract(r"<body>(.*?)<script", page)
    body = re.sub(r' style="[^"]*"', "", body)
    body = body.replace('id="workspace"', 'id="workspace" hidden').replace(
        'id="signin"', 'id="signin" hidden'
    )
    body = body.replace(
        '<div class="ben-col" id="signin"', '<form class="ben-col" id="signin"'
    )
    body, templates = body.split('<div class="ben-col" id="templates">')
    templates = re.sub(
        r'class="([^"]+)" id="([^"]+)"',
        r'class="\1 \2"',
        templates.removesuffix("</div></div>"),
    )
    body = (
        body.removesuffix("</div>")
        + '</form></div><template id="templates">'
        + templates
        + "</template>"
    )
    body = body.replace(
        'type="button" class="ben-btn" id="submit"',
        'type="submit" class="ben-btn" id="submit"',
    )
    for name, auto in [
        ("user", "username"),
        ("name", "name"),
        ("password", "current-password"),
        ("confirm", "new-password"),
    ]:
        body = body.replace(
            'id="' + name + '"',
            f'id="{name}" name="{name}" autocomplete="{auto}" aria-labelledby="{name}Label" required',
        )
    body = re.sub(
        r'type="text" class="ben-input" id="(password|confirm)"',
        r'type="password" class="ben-input" id="\1"',
        body,
    )
    if body.count('type="password"') != 2 or 'type="submit"' not in body:
        raise ValueError("BenUI form controls changed")
    (tmp / "index.html").write_text(
        """<!doctype html><html lang="en"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="theme-color" content="#0b0b0f"><title>Matinee</title>
<link rel="icon" href="/icon.svg"><link rel="manifest" href="/manifest.webmanifest">
<link rel="stylesheet" href="/benui.css"><script type="module" src="/main.js"></script>
</head><body>"""
        + body
        + """<div role="status" id="status">Opening Matinee…</div><dialog id="sheet"></dialog></body></html>"""
    )
    (tmp / "benui.css").write_text(colors + (HERE / "style.css").read_text())
    run(ben, "lang", "emit-wasm", "app.ben", "app.ll")
    clang = tool("clang", "*-clang-21*/bin/clang")
    if "wrapper" in os.path.realpath(clang):
        clang = str(next(Path("/nix/store").glob("*-clang-21*/bin/clang")))
    run(clang, "--target=wasm32-unknown-unknown", "-O2", "-c", "app.ll", "-o", "app.o")
    run(
        tool("wasm-ld", "*-lld-21*/bin/wasm-ld"),
        "--no-entry",
        "--allow-undefined",
        "--export=route",
        "--export=render",
        "app.o",
        "-o",
        "matinee.ben.wasm",
    )
    for name in [
        "main.js",
        "icon.svg",
        "manifest.webmanifest",
        "player.js",
        "push.js",
        "sw.js",
        "hls-1.7.4.min.js",
        "hls.js-LICENSE.txt",
    ]:
        src = ROOT / "web" / name
        if src.resolve() != (OUT / name).resolve():
            shutil.copyfile(src, OUT / name)
    for name in ["desktop.js", "benui.css", "matinee.ben.wasm", "index.html"]:
        shutil.copyfile(tmp / name, OUT / name)


with tempfile.TemporaryDirectory() as d:
    build(Path(d))
