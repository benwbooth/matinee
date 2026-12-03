import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window

// The tray's calendar: every episode, movie release and sports event coming
// up, as one day, a week (from the day picked on) or a month grid, in a small
// glass window opened from the tray icon. Click one to open its title in the
// main window. Hides when you click elsewhere (like a menu) or press Esc.
Window {
    id: tc
    signal openTitle(int id)
    signal openMain(string page)
    property bool testing: false

    property string mode: "week"          // day, week, month
    property date anchor: new Date()      // the day picked
    property var events: null             // null while loading
    property string failed: ""

    width: Math.round(420 * Theme.pt)
    height: Math.round(560 * Theme.pt)
    minimumWidth: 360
    minimumHeight: 420
    title: "Coming Up — Matinee"
    flags: Qt.Window | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint
    color: "transparent"

    function iso(d) { return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0") }
    function addDays(d, n) { const x = new Date(d.getFullYear(), d.getMonth(), d.getDate()); x.setDate(x.getDate() + n); return x }
    function day0(d) { return new Date(d.getFullYear(), d.getMonth(), d.getDate()) }
    function weekStart(d) { const x = day0(d); x.setDate(x.getDate() - ((x.getDay() + 6) % 7)); return x }
    // What's fetched: the whole month grid (six weeks from the Monday before
    // the 1st) in Month, else the day or the seven days from it.
    readonly property var range: {
        if (mode === "month") return { from: weekStart(new Date(anchor.getFullYear(), anchor.getMonth(), 1)), days: 42 }
        return { from: day0(anchor), days: mode === "day" ? 1 : 7 }
    }
    readonly property string heading: {
        if (mode === "day") return dayLabel(iso(anchor), true)
        if (mode === "week") { const a = range.from, b = addDays(a, 6); return Qt.formatDate(a, "d MMM") + " – " + Qt.formatDate(b, "d MMM yyyy") }
        return Qt.formatDate(anchor, "MMMM yyyy")
    }

    function popup() {
        anchor = new Date()
        if (!visible) { show() }
        raise()
        requestActivate()
        reload()
    }
    function reload() {
        if (!App.m || !App.m.signedIn) { events = []; return }
        const from = range.from, to = addDays(range.from, range.days)
        const want = iso(from) + iso(to)
        events = null
        failed = ""
        Async.get(App.m, "/api/calendar?start=" + iso(from) + "&end=" + iso(to), r => {
            if (iso(tc.range.from) + iso(addDays(tc.range.from, tc.range.days)) !== want) return
            tc.events = r || []
        }, e => { tc.failed = e || "Couldn't reach the server."; tc.events = [] })
    }
    onRangeChanged: if (visible) reload()
    function step(dir) {
        if (mode === "day") anchor = addDays(anchor, dir)
        else if (mode === "week") anchor = addDays(anchor, 7 * dir)
        else anchor = new Date(anchor.getFullYear(), anchor.getMonth() + dir, Math.min(anchor.getDate(), 28))
    }

    // Like a menu: gone when another window takes the focus.
    onActiveChanged: if (!active && visible && !testing) hide()

    function dayOf(e) { return e.all_day ? e.start.slice(0, 10) : iso(new Date(e.start)) }
    function on(day) { return (events || []).filter(e => dayOf(e) === day).sort((a, b) => (a.all_day === b.all_day ? (a.start < b.start ? -1 : 1) : (a.all_day ? -1 : 1))) }
    // Week: the days that have something, in order.
    readonly property var weekDays: {
        const out = []
        if (mode !== "week") return out
        for (let i = 0; i < 7; i++) {
            const d = iso(addDays(range.from, i))
            const items = on(d)
            if (items.length) out.push({ day: d, items: items })
        }
        return out
    }
    function dayLabel(d, long) {
        if (d === iso(new Date())) return "Today" + (long ? ", " + Qt.formatDate(new Date(d + "T12:00:00"), "d MMMM") : "")
        if (d === iso(addDays(new Date(), 1))) return "Tomorrow" + (long ? ", " + Qt.formatDate(new Date(d + "T12:00:00"), "d MMMM") : "")
        if (d === iso(addDays(new Date(), -1))) return "Yesterday"
        return Qt.formatDate(new Date(d + "T12:00:00"), long ? "dddd d MMMM" : "dddd d MMM")
    }
    function stateColor(s, live) { return live ? Theme.accentBright : s === "downloaded" ? Theme.good : s === "missing" ? Theme.danger : s === "airing" ? Theme.blue : Theme.fgTertiary }
    function stateText(s, live) { return live ? "Live now" : ({ downloaded: "On the drive", missing: "Missing", upcoming: "Coming", airing: "On air", unmonitored: "Not followed" })[s] || s }
    function timeOf(e) { return e.all_day ? "All day" : Qt.formatTime(new Date(e.start), "h:mm AP") }
    function kindIcon(k) { return ({ episode: "video-television|video-x-generic", cinema: "video-x-generic", digital: "video-x-generic|folder-download", physical: "media-optical|drive-optical", sports: "applications-games|trophy" })[k] || "view-calendar" }
    function kindText(k) { return ({ episode: "New episode", cinema: "Movie in cinemas", digital: "Movie out to stream or buy", physical: "Movie out on disc", sports: "Sports event" })[k] || "" }

    Shortcut { sequence: "Esc"; onActivated: tc.hide() }

    // ---- one event: poster (or what kind it is), title, SxxExx or league event, time ----
    component EventRow: Rectangle {
        id: row
        property var ev: ({})
        width: parent ? parent.width : 300
        height: Math.round(58 * Theme.pt)
        radius: 8
        color: rowHover.hovered ? Theme.hover : "transparent"
        HoverHandler { id: rowHover; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: tc.openTitle(row.ev.title_id) }
        Rectangle {
            id: art
            x: 6
            anchors.verticalCenter: parent.verticalCenter
            width: Math.round(32 * Theme.pt)
            height: Math.round(width * 1.5)
            radius: 4
            color: Theme.field
            clip: true
            Image {
                id: poster
                anchors.fill: parent
                visible: status === Image.Ready
                source: row.ev.poster ? App.img(row.ev.poster, 92) : ""
                sourceSize.width: 92
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
            }
            GIcon { anchors.centerIn: parent; visible: !poster.visible; name: Theme.glyph(tc.kindIcon(row.ev.kind)); tint: Theme.fgSecondary; size: 18 }
        }
        Column {
            anchors.left: art.right; anchors.leftMargin: 10
            anchors.right: when.left; anchors.rightMargin: 8
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2
            GLabel { width: parent.width; text: row.ev.title || ""; font.weight: Font.DemiBold }
            GLabel { width: parent.width; text: row.ev.subtitle || ""; color: Theme.fgSecondary; font.pixelSize: Theme.small; visible: text !== "" }
        }
        Column {
            id: when
            anchors.right: parent.right; anchors.rightMargin: 8
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2
            GLabel { anchors.right: parent.right; text: tc.timeOf(row.ev); font.pixelSize: Theme.small; color: row.ev.all_day ? Theme.fgSecondary : Theme.fg; elide: Text.ElideNone }
            Row {
                anchors.right: parent.right
                spacing: 4
                Rectangle { width: 7; height: 7; radius: 3.5; color: tc.stateColor(row.ev.status, row.ev.live); anchors.verticalCenter: parent.verticalCenter }
                GLabel { text: tc.stateText(row.ev.status, row.ev.live); font.pixelSize: Theme.caption; color: Theme.fgSecondary; elide: Text.ElideNone }
            }
        }
        GTip {
            visible: rowHover.hovered
            text: (row.ev.title || "") + (row.ev.subtitle ? "\n" + row.ev.subtitle : "") + "\n" + tc.kindText(row.ev.kind) + " · " + tc.dayLabel(tc.dayOf(row.ev), true) + (row.ev.all_day ? "" : " at " + tc.timeOf(row.ev))
                + " · " + tc.stateText(row.ev.status, row.ev.live) + "\nClick to open it in Matinee."
        }
    }

    // The 0.001 nudge (native text at fractional scales, as in every menu).
    Rectangle {
        id: panel
        x: 0.001; y: 0.001
        width: parent.width; height: parent.height
        radius: Theme.glassRadius
        color: Theme.glass
        border.color: Theme.glassRim
        border.width: 1
        clip: true

        // ---- top: what, which view, when ----
        Column {
            id: top
            x: 14; y: 12
            width: parent.width - 28
            spacing: 10
            Item {
                width: parent.width
                height: Theme.controlHeight
                GIcon { id: logo; name: "matinee|video-x-generic"; size: 20; anchors.verticalCenter: parent.verticalCenter }
                GLabel { anchors.left: logo.right; anchors.leftMargin: 8; anchors.verticalCenter: parent.verticalCenter; text: "Coming Up"; font.pixelSize: Theme.title; font.bold: true }
                GButton { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; iconName: "window-close"; tip: "Close this calendar (Esc). Matinee keeps running in the tray."; onClicked: tc.hide() }
            }
            Item {
                width: parent.width
                height: Theme.controlHeight
                Segmented {
                    id: seg
                    model: [{ text: "Day", tip: "Everything on one day" }, { text: "Week", tip: "The next seven days, from the day picked" }, { text: "Month", tip: "The whole month: pick a day to see what's on" }]
                    current: ["day", "week", "month"].indexOf(tc.mode)
                    onPicked: i => tc.mode = ["day", "week", "month"][i]
                }
                Row {
                    anchors.right: parent.right
                    spacing: 4
                    GButton { iconName: "go-previous"; flat: false; tip: tc.mode === "month" ? "The month before" : tc.mode === "week" ? "The week before" : "The day before"; onClicked: tc.step(-1) }
                    GButton { text: "Today"; flat: false; tip: "Back to today"; onClicked: tc.anchor = new Date() }
                    GButton { iconName: "go-next"; flat: false; tip: tc.mode === "month" ? "The next month" : tc.mode === "week" ? "The next week" : "The next day"; onClicked: tc.step(1) }
                }
            }
            GLabel { width: parent.width; text: tc.heading; font.pixelSize: Theme.title; font.weight: Font.DemiBold }
        }

        // ---- the events ----
        Item {
            id: body
            anchors.top: top.bottom; anchors.topMargin: 8
            anchors.bottom: foot.top; anchors.bottomMargin: 6
            x: 8; width: parent.width - 16

            // Day
            ListView {
                id: dayList
                visible: tc.mode === "day"
                anchors.fill: parent
                clip: true
                spacing: 2
                model: tc.mode === "day" && tc.events ? tc.on(tc.iso(tc.anchor)) : []
                delegate: EventRow { required property var modelData; ev: modelData; width: dayList.width }
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            }
            KineticWheel { anchors.fill: dayList; flickable: dayList; notch: 80; visible: dayList.visible }

            // Week: a heading for each day with something on
            ListView {
                id: weekList
                visible: tc.mode === "week"
                anchors.fill: parent
                clip: true
                spacing: 10
                model: tc.mode === "week" && tc.events ? tc.weekDays : []
                delegate: Column {
                    required property var modelData
                    width: weekList.width
                    spacing: 2
                    GLabel {
                        leftPadding: 6
                        text: tc.dayLabel(modelData.day, false)
                        font.pixelSize: Theme.small; font.bold: true
                        color: modelData.day === tc.iso(new Date()) ? Theme.accentBright : Theme.fgSecondary
                    }
                    Repeater {
                        model: modelData.items
                        delegate: EventRow { required property var modelData; ev: modelData; width: weekList.width }
                    }
                }
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            }
            KineticWheel { anchors.fill: weekList; flickable: weekList; notch: 80; visible: weekList.visible }

            // Month: the grid (dots for what's on), the picked day's list under it
            Item {
                id: month
                visible: tc.mode === "month"
                anchors.fill: parent
                readonly property real cellW: Math.floor((width - 12) / 7)
                readonly property real cellH: Math.round(34 * Theme.pt)
                Column {
                    id: grid
                    x: 6
                    spacing: 0
                    Row {
                        Repeater {
                            model: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                            GLabel { required property var modelData; width: month.cellW; height: 18; text: modelData; color: Theme.fgTertiary; font.pixelSize: Theme.caption; font.bold: true; horizontalAlignment: Text.AlignHCenter }
                        }
                    }
                    Repeater {
                        model: tc.mode === "month" ? 6 : 0
                        delegate: Row {
                            id: wk
                            required property int index
                            Repeater {
                                model: 7
                                delegate: Item {
                                    id: cell
                                    required property int index
                                    readonly property date day: tc.addDays(tc.range.from, wk.index * 7 + index)
                                    readonly property string key: tc.iso(day)
                                    readonly property bool inMonth: day.getMonth() === tc.anchor.getMonth()
                                    readonly property bool today: key === tc.iso(new Date())
                                    readonly property bool picked: key === tc.iso(tc.anchor)
                                    readonly property var evs: tc.events ? tc.on(key) : []
                                    width: month.cellW
                                    height: month.cellH
                                    Rectangle {
                                        anchors.fill: parent
                                        anchors.margins: 2
                                        radius: 6
                                        color: cell.picked ? Theme.selectedInactive : cellHover.hovered ? Theme.hover : "transparent"
                                        border.width: cell.today ? 1 : 0
                                        border.color: Theme.accentBright
                                    }
                                    GLabel {
                                        anchors.horizontalCenter: parent.horizontalCenter
                                        y: 4
                                        text: cell.day.getDate()
                                        font.pixelSize: Theme.small
                                        font.bold: cell.today || cell.picked
                                        color: cell.today ? Theme.accentBright : cell.inMonth ? Theme.fg : Theme.fgTertiary
                                    }
                                    Row {
                                        anchors.horizontalCenter: parent.horizontalCenter
                                        anchors.bottom: parent.bottom; anchors.bottomMargin: 5
                                        spacing: 3
                                        Repeater {
                                            model: cell.evs.slice(0, 4)
                                            Rectangle { required property var modelData; width: 5; height: 5; radius: 2.5; color: tc.stateColor(modelData.status, modelData.live) }
                                        }
                                    }
                                    HoverHandler { id: cellHover; cursorShape: Qt.PointingHandCursor }
                                    TapHandler { onTapped: tc.anchor = cell.day; onDoubleTapped: { tc.anchor = cell.day; tc.mode = "day" } }
                                    GTip {
                                        visible: cellHover.hovered
                                        text: tc.dayLabel(cell.key, true) + "\n" + (cell.evs.length === 0 ? "Nothing on." : cell.evs.length === 1 ? "1 thing on: " + cell.evs[0].title : cell.evs.length + " things on.")
                                            + "\nClick to list them below; double-click for the Day view."
                                    }
                                }
                            }
                        }
                    }
                }
                Rectangle { id: monthRule; anchors.top: grid.bottom; anchors.topMargin: 6; x: 6; width: parent.width - 12; height: 1; color: Theme.separator }
                GLabel {
                    id: monthDay
                    anchors.top: monthRule.bottom; anchors.topMargin: 6
                    leftPadding: 6
                    text: tc.dayLabel(tc.iso(tc.anchor), true)
                    font.pixelSize: Theme.small; font.bold: true; color: Theme.fgSecondary
                }
                ListView {
                    id: monthList
                    anchors.top: monthDay.bottom; anchors.topMargin: 2
                    anchors.bottom: parent.bottom
                    width: parent.width
                    clip: true
                    spacing: 2
                    model: tc.mode === "month" && tc.events ? tc.on(tc.iso(tc.anchor)) : []
                    delegate: EventRow { required property var modelData; ev: modelData; width: monthList.width }
                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                }
                KineticWheel { anchors.fill: monthList; flickable: monthList; notch: 80 }
                GLabel { anchors.horizontalCenter: monthList.horizontalCenter; y: monthList.y + 18; visible: tc.events !== null && monthList.count === 0; text: "Nothing on this day."; color: Theme.fgSecondary }
            }

            GLabel {
                anchors.centerIn: parent
                width: parent.width - 40
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                elide: Text.ElideNone
                visible: tc.events !== null && tc.mode !== "month" && (tc.failed !== "" || !App.m || !App.m.signedIn || (tc.mode === "day" ? dayList.count === 0 : weekList.count === 0))
                text: tc.failed !== "" ? tc.failed
                    : !App.m || !App.m.signedIn ? "Sign in to Matinee to see what's coming up."
                    : tc.mode === "day" ? "Nothing on this day." : "Nothing on these seven days."
                color: Theme.fgSecondary
            }
            BusyDots { anchors.centerIn: parent; running: tc.events === null; visible: running }
        }

        // ---- bottom: the legend, and the main window ----
        Item {
            id: foot
            anchors.bottom: parent.bottom; anchors.bottomMargin: 10
            x: 14; width: parent.width - 28
            height: Theme.controlHeight
            Row {
                anchors.verticalCenter: parent.verticalCenter
                spacing: 10
                Repeater {
                    model: [["downloaded", "On the drive", "Already downloaded: ready to play."], ["missing", "Missing", "Out already, but not downloaded yet."], ["upcoming", "Coming", "Not out yet."]]
                    Row {
                        required property var modelData
                        spacing: 4
                        Rectangle { width: 7; height: 7; radius: 3.5; color: tc.stateColor(modelData[0], false); anchors.verticalCenter: parent.verticalCenter }
                        GLabel { id: legendLabel; text: modelData[1]; font.pixelSize: Theme.caption; color: Theme.fgSecondary; elide: Text.ElideNone
                            HoverHandler { id: legendHover }
                            GTip { visible: legendHover.hovered; text: modelData[2] }
                        }
                    }
                }
            }
            GButton {
                anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                text: "Open Matinee"; flat: false
                tip: "Open the Matinee window at its Calendar page."
                onClicked: tc.openMain("calendar")
            }
        }
    }
}
