import QtQuick
import QtQuick.Controls.Basic

// Movies, Shows or Sports: every title as a grid of posters, sorted and
// filtered, loaded a page at a time as you scroll (GET /api/library).
Item {
    id: lib
    property string kind: "movie"           // movie, series, sports, "" all
    property string query: ""                // the toolbar's search text
    property string sort: "title"           // title, added, episode (shows), year, rating
    property bool onDisk: false
    signal open(var item)
    signal play(var item)

    ListModel { id: items }
    property int total: 0
    property bool loading: false
    property int generation: 0

    function reload() {
        items.clear()
        total = 0
        generation++
        loading = false            // a reply still on its way is for the old list
        if (App.m && App.m.signedIn) more()
    }
    function more() {
        if (loading || (items.count > 0 && items.count >= total)) return
        loading = true
        const g = generation
        const q = "/api/library?kind=" + kind + "&sort=" + sort + "&offset=" + items.count + "&limit=120"
                + (onDisk ? "&on_disk=true" : "") + (query ? "&q=" + encodeURIComponent(query) : "")
        Async.get(App.m, q, r => {
            if (g !== generation) return
            for (const it of r.items) items.append({ card: it })
            total = r.total
            loading = false
        }, e => { loading = false; if (g === generation) Async.onError(e) })
    }
    onKindChanged: reload()
    onSortChanged: reload()
    onOnDiskChanged: reload()
    onQueryChanged: queryTimer.restart()
    Timer { id: queryTimer; interval: 250; onTriggered: lib.reload() }

    Row {
        id: bar
        x: 24
        y: 14
        spacing: 10
        GLabel {
            anchors.verticalCenter: parent.verticalCenter
            text: lib.total === 1 ? "1 title" : lib.total + " titles"
            color: Theme.fgSecondary
            width: Math.round(90 * Theme.pt)
        }
        Segmented {
            readonly property var sorts: lib.kind === "movie" ? ["title", "added", "year", "rating"] : ["title", "added", "episode", "year", "rating"]
            model: lib.kind === "movie"
                ? [{ text: "A–Z", tip: "By name" }, { text: "Added", tip: "Newest in the library first" },
                   { text: "Year", tip: "Newest releases first" }, { text: "Rating", tip: "Best rated first" }]
                : [{ text: "A–Z", tip: "By name" }, { text: "Added", tip: "Newest in the library first" },
                   { text: "New Episode", tip: "The show with the newest episode on the drive first" },
                   { text: "Year", tip: "Newest releases first" }, { text: "Rating", tip: "Best rated first" }]
            current: Math.max(0, sorts.indexOf(lib.sort))
            onPicked: i => lib.sort = sorts[i]
        }
        GSwitch {
            anchors.verticalCenter: parent.verticalCenter
            text: "On the drive only"
            tip: "Only titles with a file you can play straight away"
            checked: lib.onDisk
            onToggled: lib.onDisk = checked
        }
    }

    GridView {
        id: grid
        anchors.fill: parent
        anchors.topMargin: bar.y + bar.height + 14
        clip: true
        readonly property real minCell: Math.round(148 * Theme.pt)
        readonly property int columns: Math.max(1, Math.floor((width - 32) / minCell))
        cellWidth: Math.floor((width - 32) / columns)
        cellHeight: Math.round((cellWidth - 18) * 1.5) + 62
        leftMargin: 16
        rightMargin: 16
        bottomMargin: 24
        model: items
        boundsBehavior: Flickable.StopAtBounds
        delegate: Item {
            required property var card
            width: grid.cellWidth
            height: grid.cellHeight
            PosterCard {
                anchors.horizontalCenter: parent.horizontalCenter
                posterWidth: grid.cellWidth - 18
                item: parent.card
                onOpen: i => lib.open(i)
                onPlay: i => lib.play(i)
            }
        }
        onContentYChanged: if (contentY + height > contentHeight - height) lib.more()
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
    }
    KineticWheel { anchors.fill: grid; flickable: grid; notch: 120 }
    GLabel {
        anchors.centerIn: parent
        visible: !lib.loading && items.count === 0
        text: lib.query ? "Nothing matches “" + lib.query + "”." : "No titles here yet."
        color: Theme.fgSecondary
        font.pixelSize: Theme.title
    }
    BusyDots { anchors.centerIn: parent; running: lib.loading && items.count === 0 }
}
