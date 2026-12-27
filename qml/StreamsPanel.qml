import QtQuick
import QtQuick.Controls.Basic

// The streams for a movie or an episode, as Stremio lists them: what's on
// the drive first, then releases best first ("Instant" ones Premiumize
// already has), filled in as the search goes (Torrentio's in about a second,
// your indexers' after). Click one to play it; the arrow downloads it.
Item {
    id: sp
    property var target: null            // {title_id, episode_id, label, onDrive: bool}
    property var reply: null
    property string error: ""
    property int busy: -1
    property bool instantOnly: false
    property bool showBig: false         // also the ones over the size limit (Server Settings › Streaming)
    signal stream(var req)
    signal playFile(var req)

    readonly property var sources: reply ? reply.sources.filter(s => !instantOnly || s.cached) : []
    readonly property bool searching: target !== null && (reply === null || !reply.done) && error === ""

    onTargetChanged: restart(false)
    // fresh: a new search, not the one kept from the last few minutes.
    function restart(fresh) {
        reply = null
        error = ""
        instantOnly = false
        showBig = false
        poll.stop()
        if (target) ask(fresh === true)
    }
    function ask(fresh) {
        const t = target
        const q = (t.episode_id ? "episode_id=" + t.episode_id : "title_id=" + t.title_id) + (fresh ? "&fresh=true" : "")
                  + "&device=computer" + (sp.showBig ? "&all=true" : "")
        Async.get(App.m, "/api/sources?" + q, r => {
            if (sp.target !== t) return
            sp.reply = r
            if (!r.done) poll.restart()
        }, e => { if (sp.target === t) sp.error = e })
    }
    Timer { id: poll; interval: 1500; onTriggered: if (sp.target) sp.ask(false) }

    function quality(s) {
        const res = s.resolution >= 2160 ? "4K" : s.resolution >= 1080 ? "1080p" : s.resolution >= 720 ? "720p" : s.resolution > 0 ? s.resolution + "p" : ""
        return [res, (s.hdr || []).join(" "), s.source, s.codec, s.audio].filter(x => x).join(" · ")
    }
    // The file on the drive, as the server probes it (GET /api/files/{id}/info):
    // "4K (3840×1600) · HEVC 10-bit · Dolby Vision + HDR10 · EAC3 5.1 · 12.0 GB · 28.4 Mbit/s"
    property var fileInfo: null
    readonly property int fileId: target && target.file && target.file.id ? target.file.id : 0
    onFileIdChanged: {
        fileInfo = null
        const id = fileId
        if (id > 0) Async.get(App.m, "/api/files/" + id + "/info", r => { if (id === sp.fileId) sp.fileInfo = r }, () => {})
    }
    function fileLine(f) {
        const i = sp.fileInfo
        if (!i) return f && f.size > 0 ? App.size(f.size) : ""
        const pic = i.width >= 3000 || i.height >= 2000 ? "4K" : i.width >= 1800 || i.height >= 1000 ? "1080p" : i.width >= 1200 || i.height >= 700 ? "720p" : i.height + "p"
        const a = (i.audio || [])[0]
        const ch = a && a.channels ? (a.channels === 6 ? "5.1" : a.channels === 8 ? "7.1" : a.channels === 2 ? "stereo" : a.channels + " ch") : ""
        const bits = /10/.test(i.pix_fmt || "") ? " 10-bit" : ""
        const line = [pic + " (" + i.width + "×" + i.height + ")", String(i.video_codec || "").toUpperCase() + bits, i.hdr,
                      a ? [String(a.codec || "").toUpperCase(), ch].filter(x => x).join(" ") : "",
                      i.size > 0 ? App.size(i.size) : "", i.bitrate > 0 ? (i.bitrate / 1e6).toFixed(1) + " Mbit/s" : ""].filter(x => x).join("  ·  ")
        return line + (i.release ? "\n" + i.release : "")
    }
    function ref(s) { return { title: s.title, magnet: s.magnet, download: s.download, infohash: s.infohash, indexer_id: s.indexer_id } }

    Column {
        id: head
        width: parent.width
        spacing: 6
        Row {
            width: parent.width
            spacing: 8
            GLabel { text: "Streams"; font.pixelSize: Theme.title; font.bold: true; anchors.verticalCenter: parent.verticalCenter }
            BusyDots { anchors.verticalCenter: parent.verticalCenter; running: sp.searching }
            GLabel {
                anchors.verticalCenter: parent.verticalCenter
                visible: sp.reply !== null
                text: sp.reply ? sp.sources.length + (sp.searching ? " so far" : "") : ""
                color: Theme.fgSecondary
                font.pixelSize: Theme.small
            }
        }
        GLabel { width: parent.width; text: sp.target ? sp.target.label : ""; color: Theme.fgSecondary; font.pixelSize: Theme.small; visible: text !== "" }
        GSwitch {
            visible: sp.reply !== null && (sp.reply.hidden > 0 || sp.showBig)
            text: sp.showBig ? "Showing bigger ones" : "Show " + (sp.reply ? sp.reply.hidden : 0) + " over " + (sp.reply ? sp.reply.max_gb : 0) + " GB"
            tip: "Streams over the computer's size limit (Server Settings › Streaming) are hidden: full Blu-ray copies take long to start and fill the drive."
            checked: sp.showBig
            onToggled: { sp.showBig = checked; sp.ask(false) }
        }
        GSwitch {
            visible: sp.reply !== null && sp.reply.sources.some(s => s.cached)
            text: "Instant only"
            tip: "Only releases Premiumize already has: they start straight away"
            checked: sp.instantOnly
            onToggled: sp.instantOnly = checked
        }
    }

    ListView {
        id: list
        anchors.top: head.bottom
        anchors.topMargin: 10
        anchors.bottom: foot.visible ? foot.top : parent.bottom
        anchors.bottomMargin: foot.visible ? 8 : 0
        width: parent.width
        clip: true
        spacing: 4
        header: Item {
            width: list.width
            height: sp.target && sp.target.onDrive ? driveRow.height + 4 : 0
            visible: height > 0
            Rectangle {
                id: driveRow
                width: parent.width
                height: Math.max(Math.round(52 * Theme.pt), driveCol.implicitHeight + 18)
                radius: 10
                color: driveHover.hovered ? Qt.rgba(0.75, 0.09, 0.18, 0.35) : Qt.rgba(0.75, 0.09, 0.18, 0.22)
                border.width: 1
                border.color: Qt.rgba(0.88, 0.14, 0.25, 0.5)
                HoverHandler { id: driveHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: sp.playFile({ title_id: sp.target.title_id, episode_id: sp.target.episode_id }) }
                Column {
                    id: driveCol
                    x: 14
                    width: parent.width - 28 - atOnce.width - 10
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 2
                    GLabel { text: "▶  On your drive"; font.bold: true }
                    // The file itself: picture, codecs, size and bitrate.
                    GLabel {
                        width: parent.width
                        visible: text !== ""
                        text: sp.fileLine(sp.target ? sp.target.file : null)
                        color: Theme.fgSecondary
                        font.pixelSize: Theme.caption
                        wrapMode: Text.Wrap
                        elide: Text.ElideNone
                    }
                }
                GLabel { id: atOnce; anchors.right: parent.right; anchors.rightMargin: 14; anchors.verticalCenter: parent.verticalCenter; text: "plays at once"; color: Theme.fgSecondary; font.pixelSize: Theme.small }
            }
        }
        model: sp.sources
        delegate: Rectangle {
            required property var modelData
            required property int index
            width: list.width
            height: col.implicitHeight + 16
            radius: 10
            color: rowHover.hovered ? Qt.rgba(1, 1, 1, 0.07) : Theme.card
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, 0.05)
            HoverHandler { id: rowHover; cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: sp.stream({ title_id: sp.target.title_id, episode_id: sp.target.episode_id, source: sp.ref(modelData) }) }
            Column {
                id: col
                x: 12
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - 24 - dlButton.width
                spacing: 3
                Row {
                    spacing: 7
                    Rectangle {
                        visible: modelData.cached
                        height: 17; width: instant.implicitWidth + 12; radius: 8.5
                        color: Theme.blue
                        anchors.verticalCenter: parent.verticalCenter
                        GLabel { id: instant; anchors.centerIn: parent; text: "INSTANT"; color: "white"; font.pixelSize: 9 * Theme.pt; font.weight: Font.Black }
                    }
                    GLabel { text: sp.quality(modelData) || "Unknown quality"; font.weight: Font.DemiBold }
                }
                GLabel { width: parent.width; text: modelData.title; color: Theme.fgSecondary; font.pixelSize: Theme.caption; elide: Text.ElideMiddle }
                GLabel {
                    text: [App.size(modelData.size), modelData.seeders !== null && modelData.seeders !== undefined ? "👤 " + modelData.seeders : "", modelData.indexer].filter(x => x).join("   ")
                    color: Theme.fgTertiary
                    font.pixelSize: Theme.caption
                }
                // Matinee's verdict, as an automatic grab would judge it.
                GLabel {
                    readonly property var v: modelData.verdict
                    visible: !!v
                    width: parent.width
                    wrapMode: Text.Wrap
                    elide: Text.ElideNone
                    font.pixelSize: Theme.caption
                    color: v && v.rejections && v.rejections.length ? Qt.rgba(1, 0.45, 0.45, 1) : Theme.fgSecondary
                    text: !v ? "" : [v.quality, "score " + Number(v.score).toLocaleString(Qt.locale(), "f", 0), (v.formats || []).join(", ")].filter(x => x).join("   ")
                        + (v.rejections && v.rejections.length ? "\nWouldn't be picked: " + v.rejections.join("; ") : "")
                }
            }
            GButton {
                id: dlButton
                anchors.right: parent.right
                anchors.rightMargin: 6
                anchors.verticalCenter: parent.verticalCenter
                opacity: rowHover.hovered ? 1 : 0
                iconName: "download|folder-download"
                enabled: sp.busy < 0
                // The owner: this release becomes the episode's (or movie's)
                // file, imported in place of what's there (Sonarr's
                // interactive search). Others: a plain download.
                readonly property bool forTitle: App.role === "owner" && sp.target !== null && sp.target.title_id > 0
                tip: forTitle ? "Download this release as " + (sp.target.label || "this title") + "'s file (it replaces what's on the drive)"
                              : "Download it to the drive instead (Premiumize if it has it, else qBittorrent)"
                onClicked: {
                    sp.busy = index
                    if (forTitle) {
                        const body = { title_id: sp.target.title_id, episode_ids: sp.target.episode_id ? [sp.target.episode_id] : [], source: sp.ref(modelData), size: modelData.size || 0, cached: modelData.cached === true }
                        Async.send(App.m, "POST", "/api/acquire/grab", body, r => { sp.busy = -1; App.toast(r.message) }, e => { sp.busy = -1; App.toast(e, true) })
                        return
                    }
                    Async.send(App.m, "POST", "/api/downloads/add", { links: [modelData.magnet || modelData.download], route: "auto", category: "" }, r => {
                        sp.busy = -1
                        const one = (r || [])[0] || {}
                        App.toast(one.ok ? "Downloading: " + one.message : (one.message || "Couldn't add it."), !one.ok)
                    }, e => { sp.busy = -1; App.toast(e, true) })
                }
            }
        }
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
    }
    KineticWheel { anchors.fill: list; flickable: list; notch: 100 }
    // Sites still searching (they answer later, into the cache) apart from
    // ones that failed, and a fresh search.
    Column {
        id: foot
        anchors.bottom: parent.bottom
        width: parent.width
        spacing: 6
        visible: sp.reply !== null && sp.reply.done && ((sp.reply.errors || []).length > 0)
        GLabel {
            width: parent.width
            text: {
                if (!sp.reply) return ""
                const errs = sp.reply.errors || []
                const slow = errs.filter(e => String(e[1]).startsWith("still searching")).map(e => e[0])
                const failed = errs.filter(e => !String(e[1]).startsWith("still searching")).map(e => e[0])
                return [slow.length ? "Still searching: " + slow.join(", ") : "", failed.length ? "Couldn't search: " + failed.join(", ") : ""].filter(x => x).join("\n")
            }
            color: Theme.fgTertiary
            font.pixelSize: Theme.caption
            wrapMode: Text.Wrap
            elide: Text.ElideNone
        }
        GButton { text: "Search Again"; tint: Theme.blue; tip: "A fresh search (slow sites' releases are in by now)"; onClicked: sp.restart(true) }
    }
    GLabel {
        anchors.centerIn: list
        width: list.width - 20
        visible: sp.error !== "" || (sp.reply !== null && sp.reply.done && sp.sources.length === 0)
        text: sp.error || "No releases found."
        color: Theme.fgSecondary
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        elide: Text.ElideNone
    }
}
