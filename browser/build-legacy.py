"""Build Matinee Web from the desktop QML, BenUI and BenLang browser controller."""

import html
import retained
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


def qml(name):
    return (QML / (name + ".qml")).read_text()


def extract(pattern, text):
    match = re.search(pattern, text, re.DOTALL)
    if not match:
        raise ValueError("Desktop schema changed: " + pattern)
    return match[1]


def episode_controls(tmp):
    """Translate the restricted GButton bindings in the desktop episode row."""
    predicates = {
        "r.canMark": "not locked",
        "r.canStream": "adult",
        "r.canManage": "owner",
        "r.playable": "on_disk ep",
        "!r.playable": "not on_disk ep",
        "r.frac > 0": "pos > 0.0",
        "r.ep.played": "marked",
    }
    actions = {
        "r.mark(r.ep, !r.ep.played, false)": ("mark", "watched", "mark"),
        "r.playFromStart(r.ep)": ("restart", "play", "restart"),
        "r.play(r.ep)": ("play", "play", "(target_for ep)"),
        'r.manage(r.ep, "search")': ("find", "find", "ep"),
        "manageMenu.openBelow(moreButton)": ("manage", "manage", "ep"),
        "r.stream(r.ep)": ("stream", "streams", "ep"),
    }
    rows = [
        "def episode_controls buttons:i32 ep:i32 pos:f64 locked:bool -> ()",
        '  marked = yes (g ep "played")',
        "  mark = target_for ep",
        '  set_field mark "played" (flag (not marked))',
        "  restart = target_for ep",
        '  set_field restart "start" (intref 0)',
    ]
    for block in re.findall(r"GButton\s*\{([^{}]+)\}", qml("EpisodeRow")):
        binding = dict(re.findall(r"^\s*(\w+): (.+)$", block, re.M))
        glyph, action, arg = actions.pop(binding["onClicked"])
        condition = " and ".join(
            "(" + predicates[x] + ")" for x in binding["visible"].split(" && ")
        )
        rows.append("  if " + condition)
        tip = binding["tip"]
        if " ? " in tip:
            test, choices = tip.split(" ? ", 1)
            left, right = choices.split(" : ", 1)
            tip = f"(if {predicates[test]} then lit {left} else lit {right})"
        else:
            tip = f"(lit {tip})"
        if glyph == "mark":
            rows.extend(
                [
                    "    if marked",
                    f'      _ = icon buttons "checked" {tip} "watched" mark',
                    "    else",
                ]
            )
        indent = "      " if glyph == "mark" else "    "
        rows.append(f'{indent}_ = icon buttons "{glyph}" {tip} "{action}" {arg}')
    if actions:
        raise ValueError(f"Missing desktop episode actions {list(actions)}")
    seconds = extract(r"id: upNext.*?property int secs: (\d+)", qml("PlayerView"))
    rows.insert(0, f"const desktop_countdown: i32 = {seconds}")
    (tmp / "episode.ben").write_text("\n".join(rows) + "\n")


def player_icons():
    shapes = qml("PlayerIcon")
    layers = {}
    for name in ("strokes", "fills"):
        block = extract(rf"property var {name}: \(\{{(.*?)\}}\)", shapes)
        for kind, path in re.findall(r'(\w+): "([^"]+)"', block):
            paint = (
                'fill="currentColor"'
                if name == "fills"
                else 'fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"'
            )
            layers.setdefault(kind, []).append(
                f'<path {paint} d="{html.escape(path)}"/>'
            )
    for key in ("back", "forward"):
        layers[key].append(
            '<text x="12" y="15" text-anchor="middle" font-size="8" font-weight="bold" fill="currentColor">10</text>'
        )
    return "".join(
        f'<svg class="glyph-player-{k}" viewBox="0 0 24 24" aria-hidden="true">{"".join(v)}</svg>'
        for k, v in layers.items()
    )


def player_bar(player):
    output = ["def desktop_player bar:i32 v:i32 -> ()"]
    actions = {
        "back": "j",
        "play": "k",
        "forward": "l",
        "next": "n",
        "volume": "m",
        "audio": "a",
        "info": "i",
        "crop": "c",
        "fullscreen": "f",
        "subtitles": "panel",
    }
    for block in re.findall(r"PlayerButton\s*\{([^{}]+)\}", player):
        kinds = re.findall(r'"(\w+)"', extract(r"kind: ([^;\n]+)", block))
        kind = {"muted": "volume", "restore": "fullscreen"}.get(kinds[0], kinds[0])
        if kind == "motion":
            continue  # Native mpv GPU filters
        key = actions.pop(kind)
        tips = re.findall(r'"([^"]+)"', extract(r"tip: ([^;\n]+)", block))
        tip = tips[-1] if kind in ("volume", "crop") else tips[0]
        output.append(
            f'  transport_button bar "{kind}" "player-{kind}" {json.dumps(tip, ensure_ascii=False)} "{key}"'
        )
        if kind == "volume":
            output.append(
                '  sub_range bar "volumeLevel" "Volume" "0" "1" "0.01" "volumeLevel" v'
            )
    if actions:
        raise ValueError(f"Missing desktop player controls {list(actions)}")
    return output


def player_bindings(tmp):
    """Compile PlayerView and SubtitlePanel bindings for the browser target."""
    player = qml("PlayerView")
    panel = qml("SubtitlePanel")
    interval = extract(r"id: cropTimer\s+interval: (\d+)", player)
    samples = extract(r"\+\+pv.cropSamples < (\d+)", player)
    defs = [
        f"const desktop_interval: i32 = {interval}",
        f"const desktop_samples: i32 = {samples}",
        *player_bar(player),
    ]
    codes = json.loads(extract(r"property var codes: (\[.*?\])", panel))
    titles = json.loads(extract(r"id: langPick.*?model: (\[.*?\])", panel))
    defs.append("def desktop_languages chooser:i32 -> ()")
    for code, title in zip(codes, titles, strict=True):
        defs.append(f'  option chooser (lit "{code}") (lit "{title}")')
    actions = {
        "sp.setScale": "smaller bigger",
        "sp.setPos": "higher lower",
        "sp.setDelay": "halfEarlier earlier later halfLater",
    }
    controls = re.findall(
        r'TimeButton \{ text: "([^"]+)"; tip: "([^"]+)"; onClicked: (sp\.\w+)\((.*?)\) \}',
        panel,
    )
    for key, tags in actions.items():
        defs.append(f"def desktop_{key[3:]} bar:i32 v:i32 -> ()")
        buttons = [b for b in controls if b[2] == key]
        for tag, (title, hint, _, expression) in zip(
            tags.split(), buttons, strict=True
        ):
            if tag in ("bigger", "lower", "later"):
                output = {
                    "bigger": "subSize",
                    "lower": "subPosition",
                    "later": "subtitleDelay",
                }[tag]
                defs.append(f'  attr (label bar "output" "" 0) "id" (lit "{output}")')
            defs.append(
                f'  attr (button bar (lit "{title}") "{tag}" v) "title" (lit "{hint}")'
            )
    (tmp / "player_controls.ben").write_text("\n".join(defs) + "\n")


def collection_bindings(tmp):
    """Translate the desktop segmented controls and filters in display order."""
    output = []
    library = qml("LibraryView")
    sets = re.findall(r"\[\{ text: .*?\}\]", library, re.S)
    downloads = qml("DownloadsView")
    dsets = re.findall(r"model: (\[\{ text: .*?\}\])", downloads, re.S)
    calendar = qml("CalendarView")
    sorts = re.findall(r'\["title".*?\]', library)
    filters = extract(r"dl.filter = (\[.*?\])", downloads)
    modes = extract(r"mode: (\[.*?\])", downloads)
    for key, names, block in [
        (
            "calendar",
            extract(r"current: (\[.*?\])", calendar),
            extract(r"model: (\[\{ text: .*?\}\])", calendar),
        ),
        ("movies", sorts[0], sets[0]),
        ("shows", sorts[1], sets[1]),
        ("downloadFilter", filters, dsets[0]),
        ("speed", modes, dsets[1]),
    ]:
        output.append(f"def desktop_{key} picker:i32 -> ()")
        for value, (title, tip) in zip(
            json.loads(names),
            re.findall(r'text: "([^"]+)", tip: "([^"]+)"', block),
            strict=True,
        ):
            output.append(
                f'  attr (label picker "option" "" (lit "{title}")) "value" (lit "{value}")'
            )
            output.append(
                f'  attr (select picker "option:last-child") "title" (lit "{tip}")'
            )
    output.append("def desktop_filters bar:i32 -> ()")
    for name, title in re.findall(
        r'FilterToggle \{ name: "(\w+)"; label: "([^"]+)"', qml("DiscoverView")
    ):
        check = (
            'not yes (load "upcoming")'
            if name == "releasedOnly"
            else 'yes (load "videoOnly")'
        )
        output.append(f'  switch_control bar "{title}" "{name}" ({check})')
    weekdays = extract(r'model: (\["Mon".*?\])', calendar)
    output.append(
        f'def desktop_weekdays -> i32 = split (lit "{" ".join(json.loads(weekdays))}") " "'
    )
    (tmp / "collections.ben").write_text("\n".join(output) + "\n")


def desktop(tmp):
    retained.emit(tmp)
    collection_bindings(tmp)
    player_bindings(tmp)
    episode_controls(tmp)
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
    sections = re.findall(
        r'GLabel \{ text: "(SUBTITLES|SIZE|HEIGHT|TIMING|FIND MORE)"',
        qml("SubtitlePanel"),
    )
    if len(sections) != 5:
        raise ValueError("SubtitlePanel sections changed")
    model = {
        "sections": list(
            zip(
                ("subTracks", "subSizes", "subHeights", "subTimes", "subFind"),
                sections,
                strict=True,
            )
        ),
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
    (tmp / "nav.json").write_text(json.dumps(nav))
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
        '<div class="ben-col" id="signin"',
        '<form method="post" class="ben-col" id="signin"',
    )
    body, templates = body.split('<div class="ben-col" id="templates">')
    templates = re.sub(
        r'class="([^"]+)" id="([^"]+)"',
        r'class="\1 \2"',
        templates.removesuffix("</div></div>"),
    )
    icons = json.loads((HERE / "icons.json").read_text())

    def svg(key):
        return f'<svg viewBox="0 0 24 24" class="glyph-{key}" aria-hidden="true"><path d="{icons[key]}"/></svg>'

    for key, title, _, tip, owner in json.loads((tmp / "nav.json").read_text()):
        attrs = f'title="{html.escape(tip)}"' + (' data-owner="1"' if owner else "")
        body = body.replace(
            f'data-action="{key}">', f'data-action="{key}" {attrs}>' + svg(key)
        )
    for key in ("menu", "back", "refresh"):
        body = body.replace(
            f'id="{key}">{key.title()}</button>',
            f'id="{key}" title="{key.title()}" aria-label="{key.title()}">'
            + svg(key)
            + "</button>",
        )
    templates += "".join(svg(k) for k in icons) + player_icons()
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
    # HTML permits implicit body and html end tags. Older proxies inject a
    # second development script at explicit body end tags.
    (tmp / "index.html").write_text(
        """<!doctype html><html lang="en"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="theme-color" content="#0b0b0f"><title>Matinee</title>
<link rel="icon" href="/icon.svg"><link rel="manifest" href="/manifest.webmanifest">
<link rel="stylesheet" href="/benui.css"><script type="module" src="/benui.js" data-wasm="/matinee.ben.wasm"></script>
</head><body>"""
        + body
        + """<div role="status" id="status">Opening Matinee…</div><dialog id="sheet"></dialog>"""
    )
    (tmp / "benui.css").write_text(colors + (HERE / "style.css").read_text())
    shared = Path(os.getenv("BENUI_WEB", ROOT.parent / "home-services" / "benui"))
    run(
        sys.executable,
        shared / "compile.py",
        tmp / "matinee.ben.wasm",
        shared / "hls.ben",
        tmp / "episode.ben",
        tmp / "player_controls.ben",
        tmp / "collections.ben",
        *(
            HERE / (source + ".ben")
            for source in (
                "app",
                "library",
                "activity",
                "calendar",
                "discover",
                "downloads",
                "crop",
                "subtitles",
                "sync",
                "player",
                "transport",
                "events",
            )
        ),
    )
    for name in ("icon.svg", "manifest.webmanifest"):
        src = ROOT / "web" / name
        if src.resolve() != (OUT / name).resolve():
            shutil.copyfile(src, OUT / name)
    for name in ["benui.js", "benui.css", "matinee.ben.wasm", "index.html"]:
        shutil.copyfile(tmp / name, OUT / name)


with tempfile.TemporaryDirectory() as d:
    build(Path(d))
