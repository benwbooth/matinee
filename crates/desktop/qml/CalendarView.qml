import QtQuick
import QtQuick.Controls.Basic

// What's coming: episodes, movie releases and sports for the next four
// weeks (and the past week), by day, coloured by state (on the drive,
// missing, coming). Click one to open its title.
Item {
    id: cv
    property var events: null
    signal openTitle(int id)
    function iso(d) { return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0") }
    function reload() {
        const from = new Date(); from.setDate(from.getDate() - 7)
        const to = new Date(); to.setDate(to.getDate() + 29)
        Async.get(App.m, "/api/calendar?start=" + iso(from) + "&end=" + iso(to), r => {
            cv.events = r || []
            // Start at today (the past week is above).
            Qt.callLater(() => {
                const today = iso(new Date())
                const i = cv.days.findIndex(d => d.day >= today)
                if (i >= 0) list.positionViewAtIndex(i, ListView.Beginning)
            })
        })
    }
    onVisibleChanged: if (visible && App.m && App.m.signedIn) reload()
    // [{day: "YYYY-MM-DD", items: [...]}] in order.
    readonly property var days: {
        const out = []
        for (const e of events || []) {
            const d = e.all_day ? e.start.slice(0, 10) : iso(new Date(e.start))
            let g = out.find(x => x.day === d)
            if (!g) { g = { day: d, items: [] }; out.push(g) }
            g.items.push(e)
        }
        out.sort((a, b) => a.day < b.day ? -1 : 1)
        return out
    }
    function dayLabel(d) {
        const today = iso(new Date())
        const t = new Date(); t.setDate(t.getDate() + 1)
        if (d === today) return "Today"
        if (d === iso(t)) return "Tomorrow"
        return Qt.formatDate(new Date(d + "T12:00:00"), "dddd d MMMM")
    }
    function stateColor(s, live) { return live ? Theme.accentBright : s === "downloaded" ? Theme.good : s === "missing" ? Theme.danger : s === "airing" ? Theme.blue : Theme.fgTertiary }
    function stateText(s, live) { return live ? "Live now" : ({ downloaded: "On the drive", missing: "Missing", upcoming: "Coming", airing: "On air", unmonitored: "Not followed" })[s] || s }

    ListView {
        id: list
        leftMargin: 24
        rightMargin: 24
        anchors.fill: parent
        topMargin: 16
        bottomMargin: 24
        clip: true
        spacing: 18
        model: cv.days
        Component.onCompleted: {}
        delegate: Column {
            required property var modelData
            width: list.width - 48
            spacing: 6
            GLabel {
                text: cv.dayLabel(modelData.day)
                font.pixelSize: Theme.title
                font.bold: true
                color: modelData.day === cv.iso(new Date()) ? Theme.accentBright : Theme.fg
            }
            Repeater {
                model: modelData.items
                delegate: Rectangle {
                    required property var modelData
                    width: parent.width
                    height: Math.round(54 * Theme.pt)
                    radius: 10
                    color: evHover.hovered ? Qt.rgba(1, 1, 1, 0.06) : Theme.card
                    HoverHandler { id: evHover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: cv.openTitle(parent.modelData.title_id) }
                    Rectangle { width: 4; height: parent.height - 16; y: 8; x: 6; radius: 2; color: cv.stateColor(modelData.status, modelData.live) }
                    Rectangle {
                        id: art
                        x: 18
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.round(28 * Theme.pt); height: Math.round(width * 1.5); radius: 4; color: Theme.field; clip: true
                        Image { anchors.fill: parent; source: App.img(modelData.poster, 92); fillMode: Image.PreserveAspectCrop; asynchronous: true }
                    }
                    Column {
                        anchors.left: art.right
                        anchors.leftMargin: 12
                        anchors.right: when.left
                        anchors.rightMargin: 12
                        anchors.verticalCenter: parent.verticalCenter
                        GLabel { width: parent.width; text: modelData.title; font.weight: Font.DemiBold }
                        GLabel { width: parent.width; text: modelData.subtitle; color: Theme.fgSecondary; font.pixelSize: Theme.small }
                    }
                    Column {
                        id: when
                        anchors.right: parent.right
                        anchors.rightMargin: 14
                        anchors.verticalCenter: parent.verticalCenter
                        GLabel { anchors.right: parent.right; text: modelData.all_day ? "" : Qt.formatTime(new Date(modelData.start), "h:mm AP"); color: Theme.fgSecondary; font.pixelSize: Theme.small; visible: text !== "" }
                        GLabel { anchors.right: parent.right; text: cv.stateText(modelData.status, modelData.live); color: cv.stateColor(modelData.status, modelData.live); font.pixelSize: Theme.caption; font.bold: true }
                    }
                }
            }
        }
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
    }
    KineticWheel { anchors.fill: list; flickable: list; notch: 120 }
    GLabel { anchors.centerIn: parent; visible: cv.events !== null && cv.events.length === 0; text: "Nothing coming up."; color: Theme.fgSecondary; font.pixelSize: Theme.title }
    BusyDots { anchors.centerIn: parent; running: cv.events === null }
}
