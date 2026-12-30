import QtQuick
import QtQuick.Controls.Basic

// What's coming: episodes, movie releases and sports, as a day, a week, a
// month or an agenda list, coloured by state (on the drive, missing,
// coming, live). ‹ Today › moves through time; click one to open its title.
Item {
    id: cv
    signal openTitle(int id)
    property string mode: "week"         // day, week, month, agenda
    property date anchor: new Date()     // a day inside what's shown
    property var events: null

    function iso(d) { return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0") }
    function addDays(d, n) { const x = new Date(d.getFullYear(), d.getMonth(), d.getDate()); x.setDate(x.getDate() + n); return x }
    function weekStart(d) { const x = new Date(d.getFullYear(), d.getMonth(), d.getDate()); x.setDate(x.getDate() - ((x.getDay() + 6) % 7)); return x }
    function monthGridStart(d) { return weekStart(new Date(d.getFullYear(), d.getMonth(), 1)) }
    // The days on screen.
    readonly property var range: {
        if (mode === "day") return { from: new Date(anchor.getFullYear(), anchor.getMonth(), anchor.getDate()), days: 1 }
        if (mode === "week") return { from: weekStart(anchor), days: 7 }
        if (mode === "month") return { from: monthGridStart(anchor), days: 42 }
        return { from: addDays(new Date(), -7), days: 36 }
    }
    readonly property string heading: {
        if (mode === "day") return Qt.formatDate(anchor, "dddd d MMMM yyyy")
        if (mode === "week") { const a = range.from, b = addDays(a, 6); return Qt.formatDate(a, "d MMM") + " – " + Qt.formatDate(b, a.getFullYear() === b.getFullYear() ? "d MMM yyyy" : "d MMM yyyy") }
        if (mode === "month") return Qt.formatDate(anchor, "MMMM yyyy")
        return "Coming up"
    }
    function reload() {
        const from = range.from, to = addDays(range.from, range.days)
        const want = iso(from) + iso(to)
        Async.get(App.m, "/api/calendar?start=" + iso(from) + "&end=" + iso(to), r => {
            if (iso(cv.range.from) + iso(addDays(cv.range.from, cv.range.days)) !== want) return
            cv.events = r || []
            if (cv.mode === "agenda") Qt.callLater(() => {
                const today = iso(new Date())
                const i = cv.days.findIndex(d => d.day >= today)
                if (i >= 0) agenda.positionViewAtIndex(i, ListView.Beginning)
            })
        })
    }
    onRangeChanged: if (visible && App.m && App.m.signedIn) reload()
    onVisibleChanged: if (visible && App.m && App.m.signedIn) reload()
    function step(dir) {
        if (mode === "day") anchor = addDays(anchor, dir)
        else if (mode === "week") anchor = addDays(anchor, 7 * dir)
        else if (mode === "month") anchor = new Date(anchor.getFullYear(), anchor.getMonth() + dir, 1)
    }

    function dayOf(e) { return e.all_day ? e.start.slice(0, 10) : iso(new Date(e.start)) }
    function on(day) { return (events || []).filter(e => dayOf(e) === day).sort((a, b) => a.start < b.start ? -1 : 1) }
    readonly property var days: {
        const out = []
        for (const e of events || []) {
            const d = dayOf(e)
            let g = out.find(x => x.day === d)
            if (!g) { g = { day: d, items: [] }; out.push(g) }
            g.items.push(e)
        }
        out.sort((a, b) => a.day < b.day ? -1 : 1)
        return out
    }
    function dayLabel(d) {
        const today = iso(new Date())
        if (d === today) return "Today"
        if (d === iso(addDays(new Date(), 1))) return "Tomorrow"
        return Qt.formatDate(new Date(d + "T12:00:00"), "dddd d MMMM")
    }
    function stateColor(s, live) { return live ? Theme.accentBright : s === "downloaded" ? Theme.good : s === "missing" ? Theme.danger : s === "airing" ? Theme.blue : Theme.fgTertiary }
    function stateText(s, live) { return live ? "Live now" : ({ downloaded: "On the drive", missing: "Missing", upcoming: "Coming", airing: "On air", unmonitored: "Not followed" })[s] || s }
    function timeOf(e) { return e.all_day ? "" : Qt.formatTime(new Date(e.start), "h:mm AP") }

    // ---- bar (wraps onto a second line when narrow) ----
    Flow {
        id: bar
        x: 24; y: 14
        width: parent.width - 48
        spacing: 10
        Segmented {
            model: [{ text: "Day", tip: "One day" }, { text: "Week", tip: "Monday to Sunday" }, { text: "Month", tip: "The whole month" }, { text: "Agenda", tip: "A list of what's coming, from last week on" }]
            current: ["day", "week", "month", "agenda"].indexOf(cv.mode)
            onPicked: i => cv.mode = ["day", "week", "month", "agenda"][i]
        }
        Row {
            spacing: 6
            visible: cv.mode !== "agenda"
            GButton { iconName: "go-previous"; flat: false; tip: "Back"; onClicked: cv.step(-1) }
            GButton { text: "Today"; flat: false; tip: "Back to today"; onClicked: cv.anchor = new Date() }
            GButton { iconName: "go-next"; flat: false; tip: "On"; onClicked: cv.step(1) }
        }
        GLabel { height: Theme.controlHeight; leftPadding: 6; rightPadding: 18; text: cv.heading; font.pixelSize: Theme.title; font.bold: true; verticalAlignment: Text.AlignVCenter; elide: Text.ElideNone }
        Row {
            height: Theme.controlHeight
            spacing: 14
            Repeater {
                model: [["downloaded", "On the drive"], ["missing", "Missing"], ["upcoming", "Coming"], ["airing", "On air"]]
                Row {
                    spacing: 5
                    anchors.verticalCenter: parent.verticalCenter
                    required property var modelData
                    Rectangle { width: 9; height: 9; radius: 4.5; color: cv.stateColor(modelData[0], false); anchors.verticalCenter: parent.verticalCenter }
                    GLabel { text: modelData[1]; color: Theme.fgSecondary; font.pixelSize: Theme.caption; elide: Text.ElideNone }
                }
            }
        }
    }

    Item {
        id: body
        anchors.top: bar.bottom
        anchors.topMargin: 14
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right

        // An event as a small chip (week and month).
        component Chip: Rectangle {
            id: chip
            property var ev: ({})
            property bool compact: false
            width: parent ? parent.width : 100
            readonly property real posterW: Math.round((compact ? 22 : 30) * Theme.pt)
            height: Math.max(chipCol.implicitHeight, poster.visible ? poster.height : 0) + (compact ? 6 : 10)
            radius: 6
            color: chipHover.hovered ? Qt.rgba(1, 1, 1, 0.1) : Qt.rgba(1, 1, 1, 0.05)
            HoverHandler { id: chipHover; cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: cv.openTitle(chip.ev.title_id) }
            Rectangle { width: 3; height: parent.height - 6; y: 3; x: 3; radius: 1.5; color: cv.stateColor(chip.ev.status, chip.ev.live) }
            // The box art, small.
            Rectangle {
                id: poster
                visible: !!chip.ev.poster
                x: 9
                anchors.verticalCenter: parent.verticalCenter
                width: chip.posterW
                height: Math.round(chip.posterW * 1.5)
                radius: 3
                color: Theme.field
                clip: true
                Image { anchors.fill: parent; source: chip.ev.poster ? App.img(chip.ev.poster, 90) : ""; fillMode: Image.PreserveAspectCrop; asynchronous: true; sourceSize.width: 90 }
            }
            Column {
                id: chipCol
                x: poster.visible ? poster.x + poster.width + 6 : 10
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - x - 4
                // Titles wrap as far as they need: the rows grow to fit.
                GLabel { width: parent.width; text: chip.ev.title; font.pixelSize: Theme.small; font.weight: Font.DemiBold; wrapMode: Text.Wrap; elide: Text.ElideNone }
                GLabel { visible: text !== ""; width: parent.width; text: chip.compact ? cv.timeOf(chip.ev) : [cv.timeOf(chip.ev), chip.ev.subtitle].filter(x => x).join(" · "); color: Theme.fgSecondary; font.pixelSize: Theme.caption; wrapMode: Text.Wrap; elide: Text.ElideNone }
            }
            GTip { visible: chipHover.hovered; text: chip.ev.title + (chip.ev.subtitle ? " · " + chip.ev.subtitle : "") + "\n" + cv.stateText(chip.ev.status, chip.ev.live) + (cv.timeOf(chip.ev) ? " · " + cv.timeOf(chip.ev) : "") }
        }

        // ---- day ----
        ListView {
            id: dayList
            visible: cv.mode === "day"
            anchors.fill: parent
            leftMargin: 24; rightMargin: 24; bottomMargin: 20
            clip: true
            spacing: 8
            model: cv.mode === "day" ? cv.on(cv.iso(cv.anchor)) : []
            delegate: Rectangle {
                required property var modelData
                width: dayList.width - 48
                height: Math.round(84 * Theme.pt)
                radius: 12
                color: dHover.hovered ? Qt.rgba(1, 1, 1, 0.07) : Theme.card
                HoverHandler { id: dHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: cv.openTitle(parent.modelData.title_id) }
                Rectangle { width: 4; height: parent.height - 20; y: 10; x: 8; radius: 2; color: cv.stateColor(modelData.status, modelData.live) }
                Rectangle {
                    id: dArt
                    x: 22; anchors.verticalCenter: parent.verticalCenter
                    width: Math.round(44 * Theme.pt); height: Math.round(width * 1.5); radius: 6; color: Theme.field; clip: true
                    Image { anchors.fill: parent; source: App.img(modelData.poster, 185); fillMode: Image.PreserveAspectCrop; asynchronous: true }
                }
                Column {
                    anchors.left: dArt.right; anchors.leftMargin: 16
                    anchors.right: dWhen.left; anchors.rightMargin: 12
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 3
                    GLabel { width: parent.width; text: modelData.title; font.pixelSize: Theme.title; font.weight: Font.DemiBold }
                    GLabel { width: parent.width; text: modelData.subtitle; color: Theme.fgSecondary }
                }
                Column {
                    id: dWhen
                    anchors.right: parent.right; anchors.rightMargin: 18; anchors.verticalCenter: parent.verticalCenter
                    GLabel { anchors.right: parent.right; text: cv.timeOf(modelData) || "All day"; font.weight: Font.DemiBold }
                    GLabel { anchors.right: parent.right; text: cv.stateText(modelData.status, modelData.live); color: cv.stateColor(modelData.status, modelData.live); font.pixelSize: Theme.small; font.bold: true }
                }
            }
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            KineticWheel { flickable: dayList; notch: 100 }
        }
        GLabel { anchors.centerIn: parent; visible: cv.mode === "day" && cv.events !== null && dayList.count === 0; text: "Nothing on this day."; color: Theme.fgSecondary; font.pixelSize: Theme.title }

        // ---- week: seven columns ----
        Row {
            id: week
            visible: cv.mode === "week"
            x: 24
            width: parent.width - 48
            height: parent.height - 16
            spacing: 6
            Repeater {
                model: cv.mode === "week" ? 7 : 0
                delegate: Rectangle {
                    required property int index
                    readonly property date day: cv.addDays(cv.range.from, index)
                    readonly property bool today: cv.iso(day) === cv.iso(new Date())
                    width: (week.width - 36) / 7
                    height: week.height
                    radius: 10
                    color: today ? Qt.rgba(0.75, 0.09, 0.18, 0.12) : Theme.card
                    border.width: today ? 1 : 0
                    border.color: Qt.rgba(0.88, 0.14, 0.25, 0.5)
                    Column {
                        id: wHead
                        x: 10; y: 8
                        GLabel { text: (Qt.formatDate(parent.parent.day, "ddd") || "").toUpperCase(); color: parent.parent.today ? Theme.accentBright : Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true }
                        GLabel { text: parent.parent.day.getDate(); font.pixelSize: Theme.large; font.bold: true; color: parent.parent.today ? Theme.accentBright : Theme.fg }
                    }
                    ListView {
                        id: wList
                        anchors.top: wHead.bottom; anchors.topMargin: 8
                        anchors.bottom: parent.bottom; anchors.bottomMargin: 6
                        x: 6; width: parent.width - 12
                        clip: true
                        spacing: 4
                        model: cv.on(cv.iso(parent.day))
                        delegate: Chip { required property var modelData; ev: modelData; width: wList.width }
                        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                        KineticWheel { flickable: wList; notch: 60 }
                    }
                    TapHandler { onDoubleTapped: { cv.anchor = parent.day; cv.mode = "day" } }
                }
            }
        }

        // ---- month: six weeks; a week grows taller when a day needs the room ----
        Column {
            id: month
            visible: cv.mode === "month"
            x: 24
            width: parent.width - 48
            height: parent.height - 16
            spacing: 4
            readonly property real cellW: (month.width - 24) / 7
            // A week's height when nothing needs more: six fill the view.
            readonly property real baseH: Math.max(Math.round(90 * Theme.pt), (month.height - 30) / 6)
            Row {
                spacing: 4
                Repeater {
                    model: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                    GLabel { required property var modelData; width: month.cellW; text: modelData; color: Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true; horizontalAlignment: Text.AlignHCenter }
                }
            }
            Item {
            width: parent.width
            height: parent.height - 24
            Flickable {
                id: monthFlick
                anchors.fill: parent
                contentHeight: weeks.height
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                KineticWheel { flickable: monthFlick; notch: 80 }
                Column {
                    id: weeks
                    width: parent.width
                    spacing: 4
                    Repeater {
                        model: cv.mode === "month" ? 6 : 0
                        delegate: Row {
                            id: weekRow
                            required property int index
                            spacing: 4
                            property real tallest: 0
                            function measure() {
                                let t = 0
                                for (let k = 0; k < cells.count; k++) { const c = cells.itemAt(k); if (c) t = Math.max(t, c.needed) }
                                tallest = t
                            }
                            height: Math.max(month.baseH, tallest)
                            Repeater {
                                id: cells
                                model: 7
                                delegate: Rectangle {
                                    required property int index
                                    readonly property date day: cv.addDays(cv.range.from, weekRow.index * 7 + index)
                                    readonly property bool inMonth: day.getMonth() === cv.anchor.getMonth()
                                    readonly property bool today: cv.iso(day) === cv.iso(new Date())
                                    readonly property var evs: cv.on(cv.iso(day))
                                    readonly property real needed: chips.implicitHeight + 30
                                    onNeededChanged: weekRow.measure()
                                    Component.onCompleted: weekRow.measure()
                                    width: month.cellW
                                    height: weekRow.height
                                    radius: 8
                                    color: today ? Qt.rgba(0.75, 0.09, 0.18, 0.14) : inMonth ? Theme.card : Qt.rgba(1, 1, 1, 0.015)
                                    border.width: today ? 1 : 0
                                    border.color: Qt.rgba(0.88, 0.14, 0.25, 0.5)
                                    GLabel { x: 8; y: 5; text: parent.day.getDate(); font.bold: parent.today; color: parent.today ? Theme.accentBright : parent.inMonth ? Theme.fg : Theme.fgTertiary; font.pixelSize: Theme.small }
                                    Column {
                                        id: chips
                                        x: 4; y: 24
                                        width: parent.width - 8
                                        spacing: 2
                                        Repeater {
                                            model: parent.parent.evs
                                            delegate: Chip { required property var modelData; ev: modelData; compact: true; width: chips.width }
                                        }
                                    }
                                    TapHandler { onDoubleTapped: { cv.anchor = parent.day; cv.mode = "day" } }
                                }
                            }
                        }
                    }
                }
            }
            }
        }

        // ---- agenda ----
        ListView {
            id: agenda
            visible: cv.mode === "agenda"
            anchors.fill: parent
            leftMargin: 24; rightMargin: 24; bottomMargin: 24
            clip: true
            spacing: 18
            model: cv.mode === "agenda" ? cv.days : []
            delegate: Column {
                required property var modelData
                width: agenda.width - 48
                spacing: 6
                GLabel { text: cv.dayLabel(modelData.day); font.pixelSize: Theme.title; font.bold: true; color: modelData.day === cv.iso(new Date()) ? Theme.accentBright : Theme.fg }
                Repeater {
                    model: modelData.items
                    delegate: Chip { required property var modelData; ev: modelData; width: parent.width; height: Math.round(46 * Theme.pt) }
                }
            }
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            KineticWheel { flickable: agenda; notch: 120 }
        }
    }
    BusyDots { anchors.centerIn: parent; running: cv.events === null }
}
