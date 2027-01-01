"""Project BenUI's generated desktop component trees onto HTML BenUI.

Use the same child order, groups, labels and buttons as the native registry.
Only layout and constant properties are read here. The browser controller
supplies data and handles signals, without evaluating QML in the browser.
"""

import json
import re
from dataclasses import dataclass, field
from pathlib import Path

UI = Path(__file__).resolve().parents[1] / "src/ui"


@dataclass
class Node:
    kind: str
    children: list = field(default_factory=list)
    role: str = ""
    text: str = ""
    widget: str = ""

    def bind(self, kind, *names):
        matches = [c for c in self.children if c.kind == kind]
        if len(matches) != len(names):
            raise ValueError(
                f"Desktop {self.role} expected {len(names)} {kind}, got {len(matches)}"
            )
        for c, name in zip(matches, names):
            c.role = name
        return matches

    def emit(self):
        children = [c.emit() for c in self.children]
        children = [c for c in children if c]
        if not children and not self.role:
            return ""
        widget = self.widget or {
            "GLabel": "Label",
            "PushButton": "Button",
            "GButton": "Button",
            "Row": "Row",
            "Flow": "Row",
        }.get(self.kind, "Column")
        ident = f' id="{self.role}"' if self.role else ""
        if widget in ("Label", "Button"):
            return f"ui.{widget} {json.dumps(self.text, ensure_ascii=False)}{ident}"
        return f"ui.{widget}{ident} children=[" + ",\n".join(children) + "]"


def read(name):
    nodes = {}
    ids = {}
    for line in (UI / f"{name}.ben").read_text().splitlines():
        if m := re.match(
            r'  (_q_o\d+) = ui_core\.(?:create|begin_root) "([^"]+)"', line
        ):
            nodes[m[1]] = Node(m[2])
        elif m := re.match(
            r'  (_q_o\d+) = ui_core.child "([^"]+)" _q_ctx (_q_o\d+)', line
        ):
            nodes[m[1]] = Node(m[2])
            nodes[m[3]].children.append(nodes[m[1]])
        elif m := re.match(r'  ui_core.set_id _q_ctx "(\w+)" (_q_o\d+)', line):
            if m[2] in nodes:
                ids.setdefault(m[1], nodes[m[2]])
        elif m := re.match(
            r'  ui_core.set_value (_q_o\d+) "text" \(ui_js.str (".*")\)$', line
        ):
            if m[1] in nodes:
                nodes[m[1]].text = json.loads(m[2])
    return nodes, ids


def components():
    _, ids = read("EpisodeRow")
    episode = ids["r"]
    episode.widget = "Row"
    episode.role = "episode"
    ids["num"].role = "episodeNumber"
    ids["col"].role = "copy"
    ids["col"].bind("GLabel", "overview")
    ids["titleLabel"].role = "episodeName"
    ids["upNextText"].role = "upNextText"
    ids["watchedText"].role = "watchedText"
    ids["side"].role = "side"
    (meta,) = ids["side"].bind("Column", "meta")
    meta.bind("GLabel", "aired")
    ids["downloaded"].role = "badge"
    ids["side"].bind("Item", "controls")

    _, ids = read("PosterCard")
    card = ids["card"]
    card.role = "poster"
    art = ids["poster"]
    art.role = "art"
    art.bind("GLabel", "fallbackTitle")
    tick, progress, lock = art.bind(
        "Rectangle", "watchedCheck", "watchProgress", "lockedCover"
    )
    tick.bind("GLabel", "checkText")
    lock.bind("GLabel", "lockText")
    art.bind("GButton", "posterPlay")
    ids["name"].role = "cardTitle"
    ids["sub"].role = "cardSubtitle"

    nodes, ids = read("RequestsView")
    (request,) = [
        v
        for v in nodes.values()
        if ids["info"] in v.children and ids["actions"] in v.children
    ]
    request.widget = "Row"
    request.role = "requestRow"
    ids["poster"].role = "thumb"
    ids["info"].role = "copy"
    ids["info"].bind("GLabel", "itemTitle", "requestDetails", "requestNote", "decision")
    ids["actions"].role = "actions"
    ids["actions"].bind("PushButton", "approve", "deny")

    _, ids = read("HistoryView")
    history = ids["row"]
    history.widget = "Row"
    history.role = "historyRow"
    (group,) = history.bind("Row", "historyBody")
    group.bind("Rectangle", "thumb")
    (copy,) = group.bind("Column", "copy")
    copy.bind("GLabel", "itemTitle", "episodeLabel", "historyDetails")
    history.bind("GButton", "removeHistory")

    nodes, ids = read("DiscoverCard")
    (flow,) = [
        v
        for v in nodes.values()
        if v.kind == "Flow" and any(c.kind.endswith("__CardButton") for c in v.children)
    ]
    flow.role = "discActions"
    for b in flow.bind(
        "DiscoverCard__CardButton", "discAdd", "discStream", "discAsk", "watchlist"
    ):
        b.widget = "Button"
    _, ids = read("CalendarView")
    chip = ids["chip"]
    chip.widget = "Row"
    chip.role = "calendarChip"
    ids["poster"].role = "thumb"
    ids["chipCol"].role = "copy"
    ids["chipCol"].bind("GLabel", "itemTitle", "eventTime")
    nodes, _ = read("StreamsPanel")
    (release,) = [
        v
        for v in nodes.values()
        if v.kind == "Column"
        and any(c.kind == "Row" for c in v.children)
        and len(v.children) == 4
        and v.children[-1].kind == "GLabel"
    ]
    release.role = "releaseInfo"
    (headline,) = release.bind("Row", "releaseHeading")
    (instant,) = headline.bind("Rectangle", "instant")
    instant.bind("GLabel", "instantText")
    headline.bind("GLabel", "releaseQuality")
    release.bind("GLabel", "releaseTitle", "releaseDetails", "verdict")
    (footer,) = [
        v
        for v in nodes.values()
        if v.kind == "Column" and any(c.kind == "GButton" for c in v.children)
    ]
    (again,) = footer.bind("GButton", "searchAgain")
    return [episode, card, request, history, flow, chip, release, again]


def emit(tmp):
    src = "import ui\npub def templates -> Array[ui.El]\n  [\n"
    src += ",\n".join(c.emit() for c in components()) + "\n  ]\n"
    (tmp / "retained.ben").write_text(src)
