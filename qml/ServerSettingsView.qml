import QtQuick
import QtQuick.Controls.Basic

// The server's settings (owner), as the web app shows them: groups in plain
// words, a search, every setting with what it does, "Changed" and Reset, and
// advanced plumbing (addresses, folders, logins, retired apps) behind a
// switch. Edits are saved together (PATCH /api/settings).
Item {
    id: sv
    property var list: null
    property var edits: ({})
    property string group: "general"
    property string query: ""
    property bool advanced: false
    readonly property int editCount: Object.keys(edits).length

    readonly property var groups: [
        { id: "general", title: "General", about: "The server's name and address, and notifications on your phone", sections: ["General", "Notifications"] },
        { id: "getting", title: "Getting new things", about: "How Matinee looks for and grabs what you add: how often, which sites, where details come from", sections: ["Acquisition", "Indexers", "Metadata"] },
        { id: "downloads", title: "Downloads", about: "Premiumize, qBittorrent, when downloads run and how fast", sections: ["Downloads", "Premiumize", "qBittorrent"] },
        { id: "streams", title: "Streaming", about: "How big and how sharp the streams you're offered are, on a phone and on a computer", sections: ["Streams"] },
        { id: "naming", title: "File names", about: "Where things go on the drive and how files and folders are named", sections: ["Naming"] },
        { id: "subtitles", title: "Subtitles", about: "Which languages, finding them, and syncing them to the speech", sections: ["Subtitles"] },
        { id: "cleanup", title: "Clean-up", about: "When watched files are deleted, and what happens when the drive fills up", sections: ["Clean-up"] },
        { id: "requests", title: "Requests & Discover", about: "What family members can ask for, and what Discover shows", sections: ["Requests", "Discover"] },
        { id: "library", title: "Library", about: "Where the library is and what Matinee reads into it", sections: ["Library", "Library import"] },
        { id: "maintenance", title: "Maintenance", about: "Backups, history, logs, health checks and the VPN", sections: ["Backups", "History", "Logs", "Health", "VPN"] }
    ]
    function groupOf(section) { for (const g of groups) if (g.sections.indexOf(section) >= 0) return g.id; return "general" }
    function retired(k) {
        return /^library\.(sonarr|radarr|sportarr)_/.test(k) || ["library.jellyfin_url", "library.jellyfin_username", "library.jellyfin_password", "requests.seerr_dir"].indexOf(k) >= 0
            || /^requests\.(radarr|sonarr)_/.test(k) || /^acquire\..*_mode$/.test(k)
    }
    function isAdvanced(k) {
        return retired(k) || /^(vpn|metadata|indexers)\./.test(k) || ["health.docker_url", "health.containers", "health.media_path", "qbit.url", "qbit.username", "qbit.password",
            "notify.ntfy_reply_url", "cleanup.legacy_dir", "cleanup.categories_movies", "cleanup.categories_shows", "cleanup.categories_sports", "downloads.debrid_dir",
            "downloads.debrid_retries", "downloads.debrid_lifetime_hours", "downloads.debrid_cleanup_minutes", "downloads.debrid_parallel", "subtitles.whisper_model",
            "subtitles.addons", "subtitles.searches_per_pass", "logs.level", "library.path_map", "library.stremio_storage", "library.jellyfin_db",
            "library.jellyfin_metadata", "acquire.searches_per_hour"].indexOf(k) >= 0
    }
    function reload() { Async.get(App.m, "/api/settings", r => { sv.list = r || []; sv.edits = ({}) }) }
    onVisibleChanged: if (visible && list === null && App.m && App.m.signedIn) reload()
    function valueOf(s) { return edits.hasOwnProperty(s.key) ? edits[s.key] : s.value }
    function setValue(s, v) {
        const e = Object.assign({}, edits)
        if (JSON.stringify(v) === JSON.stringify(s.value)) delete e[s.key]; else e[s.key] = v
        edits = e
    }
    function save() {
        Async.send(App.m, "PATCH", "/api/settings", edits, r => { sv.list = r; sv.edits = ({}); App.toast("Saved.") })
    }

    readonly property var shown: {
        if (!list) return []
        const q = query.trim().toLowerCase()
        return list.filter(s => advanced || !isAdvanced(s.key)).filter(s =>
            q ? (s.label + " " + s.help + " " + s.section + " " + s.key).toLowerCase().indexOf(q) >= 0 : groupOf(s.section) === group)
    }
    readonly property var sections: {
        const out = []
        for (const s of shown) if (out.indexOf(s.section) < 0) out.push(s.section)
        return out
    }
    readonly property var current: groups.find(g => g.id === group) || groups[0]

    // ---- groups on the left ----
    Column {
        id: nav
        x: 20; y: 16
        width: Math.round(220 * Theme.pt)
        spacing: 2
        GField {
            width: parent.width
            placeholderText: "Find a setting"
            iconName: "edit-find|system-search"
            clearable: true
            text: sv.query
            onTextChanged: sv.query = text
        }
        Item { width: 1; height: 8 }
        Repeater {
            model: sv.groups
            delegate: AbstractButton {
                required property var modelData
                width: nav.width
                height: Theme.sidebarRow + 4
                hoverEnabled: true
                readonly property bool on: sv.group === modelData.id && sv.query.trim() === ""
                readonly property int changed: sv.list ? sv.list.filter(s => sv.groupOf(s.section) === modelData.id && JSON.stringify(s.value) !== JSON.stringify(s.default)).length : 0
                background: Rectangle { radius: Theme.radius; color: parent.on ? Theme.selectedInactive : parent.hovered ? Theme.hover : "transparent" }
                contentItem: Item {
                    GLabel { x: 10; anchors.verticalCenter: parent.verticalCenter; text: modelData.title; color: parent.parent.on ? Theme.accentBright : Theme.fg; font.weight: Font.DemiBold }
                    Rectangle {
                        visible: parent.parent.changed > 0
                        anchors.right: parent.right; anchors.rightMargin: 8; anchors.verticalCenter: parent.verticalCenter
                        width: Math.max(20, cnt.implicitWidth + 10); height: 18; radius: 9; color: Theme.field
                        GLabel { id: cnt; anchors.centerIn: parent; text: parent.parent.parent.changed; font.pixelSize: Theme.caption }
                    }
                }
                onClicked: { sv.group = modelData.id; sv.query = "" }
                GTip { visible: parent.hovered; text: modelData.about }
            }
        }
        Item { width: 1; height: 10 }
        GSwitch {
            width: nav.width
            text: sv.advanced ? "Showing advanced" : "Show advanced"
            tip: "Addresses, folders, logins, tuning and settings for apps that are switched off"
            checked: sv.advanced
            onToggled: sv.advanced = checked
        }
    }

    // ---- the group's settings ----
    Flickable {
        id: flick
        anchors.left: nav.right
        anchors.leftMargin: 24
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.bottom: saveBar.visible ? saveBar.top : parent.bottom
        contentHeight: body.y + body.height + 40
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
        KineticWheel { flickable: flick; notch: 120 }
        Column {
            id: body
            y: 16
            width: flick.width - 24
            spacing: 14
            GLabel { text: sv.query.trim() ? "Settings matching “" + sv.query.trim() + "”" : sv.current.title; font.pixelSize: Theme.large; font.bold: true }
            GLabel { width: parent.width; text: sv.query.trim() ? (sv.advanced ? "" : "Advanced settings aren't searched while they're hidden.") : sv.current.about; color: Theme.fgSecondary; wrapMode: Text.Wrap; elide: Text.ElideNone; visible: text !== "" }
            GLabel { visible: sv.list !== null && sv.shown.length === 0; text: "Nothing here."; color: Theme.fgSecondary }
            Repeater {
                model: sv.sections
                delegate: Rectangle {
                    required property var modelData
                    width: body.width
                    height: secCol.implicitHeight + 24
                    radius: 12
                    color: Theme.card
                    border.width: 1
                    border.color: Qt.rgba(1, 1, 1, 0.05)
                    Column {
                        id: secCol
                        x: 16; y: 12
                        width: parent.width - 32
                        GLabel { text: String(modelData || "").toUpperCase(); color: Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true; font.letterSpacing: 1; bottomPadding: 6 }
                        Repeater {
                            model: sv.shown.filter(s => s.section === modelData)
                            delegate: SettingRow { width: secCol.width; setting: modelData; view: sv }
                        }
                    }
                }
            }
        }
    }
    BusyDots { anchors.centerIn: parent; running: sv.list === null }

    Rectangle {
        id: saveBar
        visible: sv.editCount > 0
        anchors.bottom: parent.bottom
        width: parent.width
        height: 56
        color: Theme.toolbar
        Rectangle { width: parent.width; height: 1; color: Theme.separator }
        Row {
            anchors.right: parent.right
            anchors.rightMargin: 24
            anchors.verticalCenter: parent.verticalCenter
            spacing: 10
            GLabel { anchors.verticalCenter: parent.verticalCenter; text: sv.editCount + (sv.editCount === 1 ? " unsaved change" : " unsaved changes"); color: Theme.fgSecondary }
            PushButton { text: "Discard"; onClicked: sv.edits = ({}) }
            PushButton { primary: true; text: "Save"; onClicked: sv.save() }
        }
    }

    component SettingRow: Item {
        id: row
        property var setting: ({})
        property var view: null
        readonly property var val: view ? view.valueOf(setting) : null
        readonly property bool changed: JSON.stringify(setting.value) !== JSON.stringify(setting.default)
        // {"type": "number", "min": 1, "max": 9, "unit": "days"}, {"type": "choice", "options": [[value, label]]}...
        readonly property string kind: setting.kind ? setting.kind.type || "" : ""
        readonly property var opts: setting.kind || null
        // Narrow: the control goes under its explanation, full width.
        readonly property bool stacked: width < Math.round(560 * Theme.pt)
        height: stacked ? text.implicitHeight + ctl.height + 30 : Math.max(text.implicitHeight, ctl.height) + 22
        Rectangle { visible: row.changed; x: -16; width: 3; height: parent.height - 10; y: 5; radius: 1.5; color: Theme.accent }
        Column {
            id: text
            y: 11
            width: row.stacked ? parent.width : parent.width - ctl.width - 24
            spacing: 3
            Flow {
                width: parent.width
                spacing: 6
                GLabel { width: Math.min(implicitWidth, parent.width); text: row.setting.label; font.weight: Font.DemiBold; wrapMode: Text.Wrap; elide: Text.ElideNone }
                Rectangle {
                    visible: row.changed
                    height: 16; width: chg.implicitWidth + 12; radius: 8; color: Qt.rgba(0.75, 0.09, 0.18, 0.3)
                    GLabel { id: chg; anchors.centerIn: parent; text: "Changed"; font.pixelSize: Theme.caption; color: Theme.accentBright }
                }
                Rectangle {
                    visible: row.view && row.view.retired(row.setting.key)
                    height: 16; width: ret.implicitWidth + 12; radius: 8; color: Theme.field
                    GLabel { id: ret; anchors.centerIn: parent; text: "Retired app"; font.pixelSize: Theme.caption; color: Theme.fgSecondary }
                }
            }
            GLabel { width: parent.width; text: row.setting.help; color: Theme.fgSecondary; font.pixelSize: Theme.small; wrapMode: Text.Wrap; elide: Text.ElideNone }
        }
        Column {
            id: ctl
            x: row.stacked ? 0 : parent.width - width
            y: row.stacked ? text.y + text.implicitHeight + 8 : 11
            width: row.stacked ? parent.width : Math.min(Math.round(280 * Theme.pt), Math.round(parent.width * 0.42))
            spacing: 4
            GField {
                visible: row.kind === "text" || row.kind === "secret" || row.kind === "number"
                width: parent.width
                echoMode: row.kind === "secret" ? TextInput.Password : TextInput.Normal
                placeholderText: row.kind === "secret" ? (row.setting.value === "set" ? "Saved; type to replace" : "Not set") : ""
                text: row.kind === "secret" ? (row.view && row.view.edits.hasOwnProperty(row.setting.key) ? row.val : "")
                    : row.val === null || row.val === undefined ? "" : String(row.val)
                onTextEdited: {
                    if (row.kind === "number") { const n = parseInt(text); if (!isNaN(n)) row.view.setValue(row.setting, n) }
                    else row.view.setValue(row.setting, text)
                }
                tip: row.kind === "number" && row.opts ? "From " + row.opts.min + " to " + row.opts.max + (row.opts.unit ? " " + row.opts.unit : "") : ""
            }
            PushButton {
                visible: row.setting.key === "tmdb.api_key" || row.setting.key === "omdb.api_key"
                text: row.setting.value === "set" ? "Change Key…" : "Get a Key…"
                tip: "Step by step: get a free key and check it works"
                onClicked: App.keyGuide(row.setting.key.split(".")[0], list => { sv.list = list })
            }
            GLabel { visible: row.kind === "number" && row.opts && row.opts.unit; text: row.opts ? row.opts.unit || "" : ""; color: Theme.fgTertiary; font.pixelSize: Theme.caption }
            GSwitch {
                visible: row.kind === "toggle"
                checked: row.val === true
                onToggled: row.view.setValue(row.setting, checked)
            }
            GCombo {
                visible: row.kind === "choice"
                width: parent.width
                model: row.kind === "choice" && row.opts && row.opts.options ? row.opts.options.map(o => o[1]) : []
                currentIndex: row.kind === "choice" && row.opts && row.opts.options ? row.opts.options.findIndex(o => o[0] === row.val) : -1
                onActivated: i => row.view.setValue(row.setting, row.opts.options[i][0])
            }
            Rectangle {
                visible: row.kind === "list"
                width: parent.width
                height: Math.round(90 * Theme.pt)
                radius: 8
                color: Theme.field
                Flickable {
                    id: listFlick
                    anchors.fill: parent
                    anchors.margins: 4
                    clip: true
                    contentWidth: width
                    contentHeight: Math.max(height, listTa.implicitHeight)
                    boundsBehavior: Flickable.StopAtBounds
                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                    KineticWheel { flickable: listFlick; notch: 60 }
                    TextArea {
                        id: listTa
                        width: listFlick.width
                        height: Math.max(listFlick.height, implicitHeight)
                        text: Array.isArray(row.val) ? row.val.join("\n") : String(row.val || "")
                        color: Theme.fg
                        font.family: Theme.family
                        font.pixelSize: Theme.small
                        renderType: Text.NativeRendering
                        wrapMode: TextEdit.Wrap
                        background: null
                        onTextChanged: if (activeFocus) row.view.setValue(row.setting, text.split("\n").map(x => x.trim()).filter(x => x))
                    }
                }
            }
            GButton {
                visible: row.changed
                text: "Reset"
                tint: Theme.blue
                tip: "Back to the default: " + (typeof row.setting.default === "string" ? (row.setting.default || "empty") : JSON.stringify(row.setting.default))
                onClicked: row.view.setValue(row.setting, null)
            }
        }
    }
}
