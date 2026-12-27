import QtQuick
import QtQuick.Controls.Basic

// Downloads: everything qBittorrent and Premiumize are fetching, in one list
// (GET /api/downloads every 2 s while shown): progress, speed, time left,
// stop / resume / remove. Matinee's own only by default (its categories and
// grabs), like the web app; the download speed mode is at the top.
Item {
    id: dl
    signal openTitle(int id)
    property var listing: null
    property var mine: null              // {categories, hashes}
    property string filter: "all"       // all, active, done, problems
    property bool mineOnly: true
    property var confirm: null           // item to remove
    property var vpn: null               // GET /api/health/vpn (TorrentVpn)

    function reload() {
        Async.get(App.m, "/api/downloads", r => dl.listing = r, () => {})
    }
    function loadVpn() { Async.get(App.m, "/api/health/vpn", r => dl.vpn = r, () => {}) }
    Timer { interval: 15000; repeat: true; running: dl.visible && App.m && App.m.signedIn; triggeredOnStart: true; onTriggered: dl.loadVpn() }
    // The VPN indicator's tooltip: the server's explanation, then each fact.
    function vpnDetails(v) {
        if (!v) return ""
        const lines = [v.explanation, ""]
        lines.push("VPN: " + (v.vpn_up ? "connected" : v.vpn_state) + (v.region ? " to " + v.region : "") + (v.server ? " (" + v.server + ")" : ""))
        if (v.exit_ip) lines.push("The internet sees: " + v.exit_ip + (v.exit_city || v.exit_country ? " (" + [v.exit_city, v.exit_country].filter(x => !!x).join(", ") + ")" : "")
                                 + (v.ip_differs_from_home === true ? ", not your home address" : v.ip_differs_from_home === false ? " — your home address!" : ""))
        lines.push("Kill switch: " + (v.kill_switch ? "on (nothing can leave outside the VPN)" : "not confirmed"))
        lines.push("qBittorrent tied to the VPN only: " + (v.bound_to_vpn ? "yes" : "no"))
        lines.push("Forwarded port: " + (v.forwarded_port || "none")
                   + (v.listen_port ? " · qBittorrent listens on " + v.listen_port + (v.port_matches ? " (matches)" : " (doesn't match)") : ""))
        lines.push("Others can connect in: " + (v.connectable ? "yes" : "no" + (v.qbit_status ? " (qBittorrent says " + v.qbit_status + ")" : "")))
        return lines.join("\n")
    }
    // The clipboard, through a hidden text editor (QML has no clipboard API).
    TextEdit { id: clipboard; visible: false }
    function copyPath(p) {
        clipboard.text = p
        clipboard.selectAll()
        clipboard.copy()
        App.toast("Copied " + p)
    }
    // The folder it's in, in the file manager (a folder download: its parent, showing it).
    function showInFiles(p) {
        const dir = p.replace(/\/+$/, "").replace(/\/[^\/]*$/, "") || "/"
        Qt.openUrlExternally("file://" + dir.split("/").map(encodeURIComponent).join("/"))
    }
    component LinkButton: AbstractButton {
        id: lb
        property string tip: ""
        hoverEnabled: true
        anchors.verticalCenter: parent ? parent.verticalCenter : undefined
        contentItem: GLabel { text: lb.text; color: Theme.blue; font.pixelSize: Theme.caption; font.underline: lb.hovered }
        background: null
        GTip { visible: lb.hovered && lb.tip !== ""; text: lb.tip }
    }
    function loadMine() { Async.get(App.m, "/api/downloads/mine", r => dl.mine = r, () => {}) }
    Timer { interval: 2000; repeat: true; running: dl.visible && App.m && App.m.signedIn; triggeredOnStart: true; onTriggered: dl.reload() }
    Timer { interval: 60000; repeat: true; running: dl.visible && App.m && App.m.signedIn; triggeredOnStart: true; onTriggered: dl.loadMine() }

    function ours(it) {
        if (!mineOnly || !mine || it.source !== "qbittorrent") return true
        const h = String(it.id).replace(/^qbit:/, "").toLowerCase()
        return (mine.hashes || []).indexOf(h) >= 0 || (mine.categories || []).some(c => it.category === c || it.category.indexOf(c + "/") === 0)
    }
    readonly property var items: {
        const all = (listing && listing.items) || []
        return all.filter(it => ours(it)).filter(it => {
            if (filter === "active") return ["dl", "stalled", "queued", "checking", "cloud"].indexOf(it.class) >= 0
            if (filter === "done") return ["done", "up"].indexOf(it.class) >= 0
            if (filter === "problems") return it.class === "error" || !!it.error
            return true
        })
    }
    function rate(b) { return b > 0 ? App.size(b) + "/s" : "" }
    function eta(s) {
        if (!s || s <= 0 || s >= 8640000) return ""
        const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60
        return h > 0 ? h + " h " + m + " min left" : (m > 0 ? m + " min left" : "under a minute left")
    }
    function act(it, action) {
        if (it.source === "qbittorrent") {
            const path = action === "pause" ? "torrents/stop" : action === "resume" ? "torrents/start" : ""
            if (path) Async.form(App.m, "/api/qbit/" + path, { hashes: String(it.id).replace(/^qbit:/, "") }, () => reload())
        } else {
            Async.send(App.m, "POST", "/api/downloads/debrid/" + String(it.id).replace(/^\D+/, "") + "/" + action, null, () => reload())
        }
    }
    function remove(it, files) {
        if (it.source === "qbittorrent") Async.form(App.m, "/api/qbit/torrents/delete", { hashes: String(it.id).replace(/^qbit:/, ""), deleteFiles: files ? "true" : "false" }, () => reload())
        else Async.send(App.m, "POST", "/api/downloads/debrid/" + String(it.id).replace(/^\D+/, "") + "/delete" + (files ? "?files=true" : ""), null, () => reload())
    }

    // ---- top bar: wraps onto a second line when the window is narrow ----
    Flow {
        id: bar
        x: 24; y: 14
        width: parent.width - 48
        spacing: 14
        Segmented {
            model: [{ text: "All", tip: "Everything" }, { text: "Active", tip: "Downloading, queued or waiting" },
                    { text: "Done", tip: "Finished or seeding" }, { text: "Problems", tip: "Errors and stalled ones" }]
            current: ["all", "active", "done", "problems"].indexOf(dl.filter)
            onPicked: i => dl.filter = ["all", "active", "done", "problems"][i]
        }
        // Torrent protection at a glance: green = VPN + kill switch + open
        // port, amber = protected but slower, red = not protected / stopped.
        Rectangle {
            id: vpnPill
            visible: dl.vpn !== null
            height: Theme.controlHeight
            width: vpnRow.implicitWidth + 20
            radius: height / 2
            readonly property color tone: !dl.vpn ? Theme.fgTertiary : dl.vpn.level === "info" ? Theme.good : dl.vpn.level === "warning" ? "#f5a623" : Theme.danger
            color: Qt.rgba(tone.r, tone.g, tone.b, 0.14)
            border.width: 1
            border.color: Qt.rgba(tone.r, tone.g, tone.b, 0.35)
            Row {
                id: vpnRow
                anchors.centerIn: parent
                spacing: 7
                Rectangle { width: 8; height: 8; radius: 4; color: vpnPill.tone; anchors.verticalCenter: parent.verticalCenter }
                GLabel {
                    anchors.verticalCenter: parent.verticalCenter
                    text: dl.vpn ? dl.vpn.headline : ""
                    font.pixelSize: Theme.small
                    color: Theme.fg
                }
            }
            HoverHandler { id: vpnHover }
            GTip { visible: vpnHover.hovered; text: dl.vpnDetails(dl.vpn) }
        }
        GSwitch {
            height: Theme.controlHeight
            text: "Matinee's only"
            tip: "On: only what Matinee grabbed, streams and its media categories. Off: everything in qBittorrent."
            checked: dl.mineOnly
            onToggled: dl.mineOnly = checked
        }
        Row {
            spacing: 10
            Segmented {
                model: [{ text: "Auto", tip: "Follow the download windows (Server Settings › Downloads)" }, { text: "Full", tip: "Full speed now" }, { text: "Slow", tip: "Slow now (leaves the connection for watching)" }]
                current: dl.listing && dl.listing.speed ? ["auto", "full", "slow"].indexOf(String(dl.listing.speed.mode).toLowerCase()) : 0
                onPicked: i => Async.send(App.m, "POST", "/api/downloads/speed", { mode: ["auto", "full", "slow"][i] }, () => dl.reload())
            }
            GLabel {
                anchors.verticalCenter: parent.verticalCenter
                text: dl.listing && dl.listing.speed ? "Now " + dl.listing.speed.effective : ""
                color: Theme.fgSecondary
                font.pixelSize: Theme.small
                GTip { visible: speedHover.hovered && !!dl.listing && !!dl.listing.speed && !!dl.listing.speed.reason; text: dl.listing && dl.listing.speed ? dl.listing.speed.reason : "" }
                HoverHandler { id: speedHover }
            }
        }
    }
    GLabel {
        id: guard
        anchors.top: bar.bottom
        anchors.topMargin: 8
        x: 24
        width: parent.width - 48
        visible: dl.listing !== null && !!dl.listing.guard
        text: dl.listing && dl.listing.guard ? "⚠ " + dl.listing.guard : ""
        color: Theme.danger
        wrapMode: Text.Wrap
        elide: Text.ElideNone
    }

    // ---- the list ----
    ListView {
        id: list
        leftMargin: 24
        rightMargin: 24
        anchors.top: guard.visible ? guard.bottom : bar.bottom
        anchors.topMargin: 12
        anchors.bottom: parent.bottom
        width: parent.width
        clip: true
        spacing: 6
        bottomMargin: 20
        model: dl.items
        delegate: Rectangle {
            id: dlRow
            required property var modelData
            width: list.width - 48
            height: Math.max(Math.round(62 * Theme.pt), info.implicitHeight + 20)
            radius: 10
            color: rowHover.hovered ? Qt.rgba(1, 1, 1, 0.06) : Theme.card
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, 0.05)
            HoverHandler { id: rowHover }
            readonly property bool bad: modelData.class === "error" || !!modelData.error
            readonly property bool paused: modelData.class === "stopped"
            Rectangle {
                x: 12
                anchors.verticalCenter: parent.verticalCenter
                width: 30; height: 30; radius: 8
                color: modelData.source === "qbittorrent" ? Qt.rgba(0.23, 0.48, 1, 0.18) : Qt.rgba(0.75, 0.09, 0.18, 0.22)
                GLabel {
                    anchors.centerIn: parent
                    text: modelData.source === "qbittorrent" ? "qB" : "PM"
                    font.pixelSize: Theme.caption
                    font.weight: Font.Black
                    color: modelData.source === "qbittorrent" ? Theme.blue : Theme.accentBright
                }
                GTip { visible: srcHover.hovered; text: modelData.source === "qbittorrent" ? "qBittorrent" : "Premiumize" }
                HoverHandler { id: srcHover }
            }
            Column {
                id: info
                x: 54
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - 54 - side.width - 24
                spacing: 5
                GLabel { width: parent.width; text: modelData.name; font.weight: Font.DemiBold }
                // The title it was grabbed for: a link to its page.
                AbstractButton {
                    id: titleLink
                    visible: !!dlRow.modelData.title_id
                    hoverEnabled: true
                    text: "For " + (dlRow.modelData.title || "") + "  ›"
                    contentItem: GLabel { text: titleLink.text; color: Theme.blue; font.pixelSize: Theme.small; font.weight: Font.Medium; font.underline: titleLink.hovered }
                    background: null
                    onClicked: dl.openTitle(dlRow.modelData.title_id)
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    GTip { visible: titleLink.hovered; text: "Open its page" }
                }
                Rectangle {
                    width: parent.width
                    height: 4
                    radius: 2
                    color: Theme.field
                    Rectangle {
                        width: parent.width * Math.max(0, Math.min(1, modelData.progress || 0))
                        height: parent.height
                        radius: 2
                        color: parent.parent.parent.bad ? Theme.danger : (modelData.progress >= 1 ? Theme.good : Theme.blue)
                    }
                }
                GLabel {
                    width: parent.width
                    color: parent.parent.bad ? Theme.danger : Theme.fgSecondary
                    font.pixelSize: Theme.caption
                    text: modelData.error ? modelData.state + ": " + modelData.error
                        : [modelData.state, Math.round((modelData.progress || 0) * 100) + "%",
                           modelData.size > 0 ? App.size(modelData.done) + " of " + App.size(modelData.size) : "",
                           dl.rate(modelData.speed), dl.eta(modelData.eta), modelData.category].filter(x => x).join("  ·  ")
                }
                // Where it is on the drive: the full path, Copy, Show in Files.
                Row {
                    visible: !!dlRow.modelData.path
                    width: parent.width
                    spacing: 10
                    GLabel {
                        id: pathText
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.min(implicitWidth, parent.width - copyLink.width - showLink.width - 20)
                        text: dlRow.modelData.path || ""
                        color: Theme.fgTertiary
                        font.pixelSize: Theme.caption
                        font.family: "monospace"
                        elide: Text.ElideMiddle
                        HoverHandler { id: pathHover }
                        GTip { visible: pathHover.hovered; text: dlRow.modelData.path || "" }
                    }
                    LinkButton { id: copyLink; text: "Copy"; tip: "Copy the full path"; onClicked: dl.copyPath(dlRow.modelData.path) }
                    LinkButton { id: showLink; text: "Show in Files"; tip: "Open the folder it's in"; onClicked: dl.showInFiles(dlRow.modelData.path) }
                }
            }
            Row {
                id: side
                anchors.right: parent.right
                anchors.rightMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4
                opacity: rowHover.hovered ? 1 : 0.0
                Behavior on opacity { NumberAnimation { duration: 120 } }
                GButton {
                    visible: ["dl", "stalled", "queued", "up", "cloud"].indexOf(modelData.class) >= 0
                    iconName: "media-playback-pause"
                    tip: "Stop"
                    onClicked: dl.act(modelData, "pause")
                }
                GButton {
                    visible: parent.parent.paused || modelData.class === "error"
                    iconName: "media-playback-start"
                    tip: modelData.source === "qbittorrent" ? "Start" : "Try again"
                    onClicked: dl.act(modelData, modelData.source === "qbittorrent" ? "resume" : (modelData.class === "error" ? "retry" : "resume"))
                }
                GButton { iconName: "edit-delete"; tip: "Remove…"; onClicked: dl.confirm = modelData }
            }
        }
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
    }
    KineticWheel { anchors.fill: list; flickable: list; notch: 100 }
    GLabel {
        anchors.centerIn: list
        visible: dl.listing !== null && dl.items.length === 0
        text: dl.filter === "all" ? "Nothing downloading." : "Nothing here."
        color: Theme.fgSecondary
        font.pixelSize: Theme.title
    }
    BusyDots { anchors.centerIn: parent; running: dl.listing === null }

    Sheet {
        id: confirmSheet
        visible: dl.confirm !== null
        title: dl.confirm ? "Remove “" + dl.confirm.name + "”?" : ""
        message: "Remove it from the list only, or its downloaded files too. Files already imported into the library stay either way."
        onClosed: dl.confirm = null
        buttons: [
            PushButton { text: "Cancel"; onClicked: confirmSheet.close() },
            PushButton { text: "Remove"; tip: "Keep the files"; onClicked: { dl.remove(dl.confirm, false); confirmSheet.close() } },
            PushButton { destructive: true; text: "Remove with Files"; tip: "Delete what it downloaded too"; onClicked: { dl.remove(dl.confirm, true); confirmSheet.close() } }
        ]
    }
}
