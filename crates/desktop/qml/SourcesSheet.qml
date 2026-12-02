import QtQuick
import QtQuick.Controls.Basic

// Stream or download: the releases your indexers have for a movie or an
// episode, best first. "Instant" ones Premiumize already has play straight
// away; the rest Premiumize fetches into the cloud first (nothing is saved on
// the drive). Download puts it on the drive (Premiumize if it has it, else
// qBittorrent).
Sheet {
    id: ss
    property var target: null            // {title_id, episode_id, label}
    property var reply: null
    property string error: ""
    property int busy: -1
    property int waited: 0
    signal stream(var req)
    title: target ? "Stream or download" : ""
    message: target ? target.label : ""
    width: Math.min(parent ? parent.width - 60 : 900, Math.round(860 * Theme.pt))

    function openFor(t) {
        target = t
        reply = null
        error = ""
        waited = 0
        open()
        const q = t.episode_id ? "episode_id=" + t.episode_id : "title_id=" + t.title_id
        Async.get(App.m, "/api/sources?" + q, r => { if (ss.target === t) ss.reply = r }, e => { if (ss.target === t) ss.error = e })
    }
    function quality(s) {
        const res = s.resolution >= 2160 ? "4K" : s.resolution >= 1080 ? "1080p" : s.resolution >= 720 ? "720p" : s.resolution > 0 ? s.resolution + "p" : ""
        return [res, s.source, s.codec, (s.hdr || []).join(" "), s.audio, App.size(s.size), s.pack ? "season pack" : ""].filter(x => x).join(" · ")
    }
    function ref(s) { return { title: s.title, magnet: s.magnet, download: s.download, infohash: s.infohash, indexer_id: s.indexer_id } }

    Item {
        width: parent.width
        height: Math.min(Math.round(440 * Theme.pt), Math.max(80, list.contentHeight))
        BusyDots { id: dots; anchors.centerIn: parent; running: ss.reply === null && ss.error === "" }
        // What the dots are waiting on (the server answers within half a
        // minute; slow sites go on searching and show up next time).
        GLabel {
            visible: dots.running
            anchors.top: dots.bottom
            anchors.topMargin: Math.round(10 * Theme.pt)
            anchors.horizontalCenter: parent.horizontalCenter
            text: "Searching your indexers" + (ss.waited >= 3 ? " · " + ss.waited + " s" : "…")
            color: Theme.fgTertiary
            font.pixelSize: Theme.small
        }
        Timer { interval: 1000; repeat: true; running: dots.running; onTriggered: ss.waited++ }
        GLabel {
            anchors.centerIn: parent
            visible: ss.error !== "" || (ss.reply !== null && ss.reply.sources.length === 0)
            text: ss.error || "No releases found on your indexers."
            color: Theme.fgSecondary
        }
        ListView {
            id: list
            anchors.fill: parent
            clip: true
            spacing: 2
            model: ss.reply ? ss.reply.sources : []
            delegate: Rectangle {
                required property var modelData
                required property int index
                width: list.width
                height: col.implicitHeight + 16
                radius: Theme.radius
                color: rowHover.hovered ? Theme.hover : "transparent"
                HoverHandler { id: rowHover }
                Column {
                    id: col
                    x: 10
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - buttons.width - 30
                    spacing: 3
                    Row {
                        spacing: 8
                        Rectangle {
                            visible: modelData.cached
                            height: 18; width: instant.implicitWidth + 12; radius: 9
                            color: Theme.blue
                            anchors.verticalCenter: parent.verticalCenter
                            GLabel { id: instant; anchors.centerIn: parent; text: "INSTANT"; color: "white"; font.pixelSize: 9.5 * Theme.pt; font.weight: Font.Black }
                        }
                        GLabel { text: ss.quality(modelData); font.weight: Font.DemiBold }
                    }
                    GLabel { width: parent.width; text: modelData.title; color: Theme.fgSecondary; font.pixelSize: Theme.small }
                    GLabel {
                        text: [modelData.indexer, modelData.seeders !== null && modelData.seeders !== undefined ? modelData.seeders + " seeders" : "", (modelData.languages || []).join(", ")].filter(x => x).join("  ·  ")
                        color: Theme.fgTertiary
                        font.pixelSize: Theme.caption
                    }
                }
                Row {
                    id: buttons
                    anchors.right: parent.right
                    anchors.rightMargin: 10
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 8
                    PushButton {
                        primary: true
                        text: "▶ Stream"
                        tip: modelData.cached ? "Play it now, straight from Premiumize" : "Premiumize fetches it first, then it plays; nothing is saved on the drive"
                        onClicked: {
                            const t = ss.target
                            ss.close()
                            ss.stream({ title_id: t.title_id, episode_id: t.episode_id, source: ss.ref(modelData) })
                        }
                    }
                    PushButton {
                        text: ss.busy === index ? "Adding…" : "Download"
                        enabled: ss.busy < 0
                        tip: "Download it to the drive (Premiumize if it has it, else qBittorrent)"
                        onClicked: {
                            ss.busy = index
                            Async.send(App.m, "POST", "/api/downloads/add", { links: [modelData.magnet || modelData.download], route: "auto", category: "" }, r => {
                                ss.busy = -1
                                const one = (r || [])[0] || {}
                                App.toast(one.ok ? "Downloading: " + one.message : (one.message || "Couldn't add it."), !one.ok)
                            }, e => { ss.busy = -1; App.toast(e, true) })
                        }
                    }
                }
            }
        }
        KineticWheel { anchors.fill: list; flickable: list; notch: 100 }
    }
    GLabel {
        width: parent.width
        visible: ss.reply !== null && (ss.reply.errors || []).length > 0
        text: {
            if (!ss.reply) return ""
            const errs = ss.reply.errors || []
            const slow = errs.filter(e => String(e[1]).startsWith("still searching")).map(e => e[0])
            const failed = errs.filter(e => !String(e[1]).startsWith("still searching")).map(e => e[0])
            return [slow.length ? "Still searching: " + slow.join(", ") + " (Search Again in a minute for their releases)" : "",
                    failed.length ? "Couldn't search: " + failed.join(", ") : ""].filter(x => x).join("\n")
        }
        color: Theme.fgTertiary
        font.pixelSize: Theme.caption
        wrapMode: Text.Wrap
        elide: Text.ElideNone
    }
    buttons: [
        PushButton {
            text: "Search Again"
            visible: ss.reply !== null || ss.error !== ""
            onClicked: ss.openFor(ss.target)
        },
        PushButton { text: "Close"; onClicked: ss.close() }
    ]
}
