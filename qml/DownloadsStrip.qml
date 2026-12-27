import QtQuick
import QtQuick.Controls.Basic

// What Matinee is downloading, always in sight (the owner's): a pill at the
// bottom of the window while anything downloads or has just landed, one
// line when collapsed ("1 downloading · Dexter S02E06 43%"), a row per
// download when open. Asks GET /api/acquire/queue every 3 s while shown.
Item {
    id: ds
    // Only asked for while this is true (signed in as the owner, not playing).
    property bool live: false
    property bool open: false
    property bool hidden: false
    signal showAll()
    signal openTitle(int id)

    property var queue: []
    // Still going, or finished in the last two minutes (so "Imported" is seen).
    readonly property var items: queue.filter(q => {
        if (q.state === "downloading" || q.state === "importing") return true
        const t = Date.parse(q.updated_at)
        return (q.state === "imported" || q.state === "failed") && !isNaN(t) && Date.now() - t < 120000
    })
    readonly property var active: items.filter(q => q.state === "downloading" || q.state === "importing")
    onItemsChanged: if (items.length === 0) hidden = false
    visible: live && items.length > 0
    width: hidden ? (miniRow.implicitWidth + 20) : Math.min(parent.width - 32, Math.round(460 * Theme.pt))
    height: box.height
    function reload() {
        if (!live) return
        Async.get(App.m, "/api/acquire/queue", r => { ds.queue = r || [] }, () => {})
    }
    onLiveChanged: if (live) reload(); else queue = []
    Timer { interval: 3000; repeat: true; running: ds.live; onTriggered: ds.reload() }

    function stateText(q) {
        if (q.state === "downloading") return Math.round(q.progress * 100) + "%  ·  " + (q.route === "premiumize" ? "Premiumize" : "qBittorrent") + (q.message ? "  ·  " + q.message : "")
        if (q.state === "importing") return "Moving it into the library…"
        if (q.state === "imported") return "Done: in the library"
        return "Failed: " + (q.message || "trying another release")
    }
    function tone(q) { return q.state === "failed" ? Qt.rgba(1, 0.45, 0.45, 1) : q.state === "imported" ? Qt.rgba(0.45, 0.85, 0.5, 1) : Theme.fgSecondary }

    Rectangle {
        id: box
        width: parent.width
        height: ds.hidden ? (miniRow.implicitHeight + 14) : (col.implicitHeight + 20)
        radius: ds.hidden ? height / 2 : 12
        color: Qt.rgba(0.09, 0.09, 0.11, 0.96)
        border.width: 1
        border.color: Qt.rgba(1, 1, 1, 0.12)
        // Minimized corner badge: click to bring the strip back.
        Row {
            id: miniRow
            visible: ds.hidden
            anchors.centerIn: parent
            spacing: 5
            GLabel {
                text: ds.active.length ? "⬇ " + ds.active.length : "✓"
                font.weight: Font.Medium
                font.pixelSize: Theme.small
                color: "white"
            }
        }
        Item {
            visible: ds.hidden
            anchors.fill: parent
            TapHandler { onTapped: ds.hidden = false }
            HoverHandler { id: miniHover; cursorShape: Qt.PointingHandCursor }
            GTip { visible: miniHover.hovered; text: "Show downloads" }
        }
        Column {
            id: col
            visible: !ds.hidden
            x: 12; y: 10
            width: parent.width - 24
            spacing: 8
            // The one line that's always there: click to open or close.
            Item {
                width: parent.width
                height: Math.round(24 * Theme.pt)
                Item {
                    anchors.left: parent.left
                    anchors.right: dismissBtn.left
                    anchors.rightMargin: 6
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    GLabel {
                        anchors.left: parent.left
                        anchors.right: chevron.left
                        anchors.rightMargin: 8
                        anchors.verticalCenter: parent.verticalCenter
                        readonly property var first: ds.active[0] || ds.items[0] || null
                        text: (ds.active.length ? "⬇  " + ds.active.length + " downloading" : "✓  Downloads finished")
                            + (first && !ds.open ? "   ·   " + first.title + (first.what ? " " + first.what : "") + (first.state === "downloading" ? "  " + Math.round(first.progress * 100) + "%" : "") : "")
                        font.weight: Font.Medium
                        color: "white"
                    }
                    GLabel { id: chevron; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; text: ds.open ? "▾" : "▴"; color: Theme.fgSecondary }
                    TapHandler { onTapped: ds.open = !ds.open }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
                Item {
                    id: dismissBtn
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.round(22 * Theme.pt)
                    height: Math.round(22 * Theme.pt)
                    Rectangle {
                        anchors.fill: parent
                        radius: width / 2
                        color: dismissHover.hovered ? Qt.rgba(1, 1, 1, 0.14) : "transparent"
                    }
                    GLabel {
                        anchors.centerIn: parent
                        text: "×"
                        font.pixelSize: Theme.body
                        color: dismissHover.hovered ? "white" : Theme.fgSecondary
                    }
                    TapHandler { onTapped: { ds.open = false; ds.hidden = true } }
                    HoverHandler { id: dismissHover; cursorShape: Qt.PointingHandCursor }
                    GTip { visible: dismissHover.hovered; text: "Hide downloads bar" }
                }
            }
            Repeater {
                model: ds.open ? ds.items : []
                delegate: Column {
                    id: qRow
                    required property var modelData
                    width: col.width
                    spacing: 3
                    // Click: the title it's for.
                    TapHandler { onTapped: if (qRow.modelData.title_id) ds.openTitle(qRow.modelData.title_id) }
                    HoverHandler { id: qHover; cursorShape: Qt.PointingHandCursor }
                    GTip { visible: qHover.hovered; text: "Open " + qRow.modelData.title }
                    GLabel { width: parent.width; text: modelData.title + (modelData.what ? "  " + modelData.what : "") + "  ›"; color: qHover.hovered ? Theme.accentBright : "white"; font.pixelSize: Theme.small; font.weight: Font.Medium }
                    GLabel { width: parent.width; text: modelData.release_title; color: Theme.fgTertiary; font.pixelSize: Theme.caption; elide: Text.ElideMiddle }
                    Rectangle {
                        visible: modelData.state === "downloading"
                        width: parent.width; height: 3; radius: 1.5
                        color: Theme.field
                        Rectangle { width: parent.width * Math.max(0, Math.min(1, modelData.progress)); height: parent.height; radius: 1.5; color: Theme.accentBright }
                    }
                    GLabel { width: parent.width; text: ds.stateText(modelData); color: ds.tone(modelData); font.pixelSize: Theme.caption; wrapMode: Text.Wrap; elide: Text.ElideNone }
                }
            }
            GButton {
                visible: ds.open
                text: "Open Downloads"
                tip: "Everything Matinee is downloading or has downloaded"
                onClicked: ds.showAll()
            }
        }
    }
}
