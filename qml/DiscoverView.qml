import QtQuick
import QtQuick.Controls.Basic
import QtCore as QC

// Discover, laid out like Seerr: rows of what's trending, popular, coming
// soon and top rated (in the library or not), a search over every movie and
// show, and "See all" for a whole row with a genre filter. Every card opens
// its title's page; titles not in the library are put in the catalog
// unmonitored (nothing downloads) so their page can Stream or Add them.
// "On video only" keeps just the movies out on digital or disc (shows stay);
// "Released only" (on unless turned off) leaves out what isn't out yet.
Item {
    id: dv
    property string query: ""            // the toolbar's search text
    signal openTitle(int id)
    signal streamTitle(int id)
    property var rows: null
    property var results: null
    property var browsing: null          // {key, title} while a row is open in full
    property var browseItems: []
    property int browsePage: 1
    property string browseGenre: ""
    property var genres: []
    property bool browseDone: false
    property bool browseLoading: false
    QC.Settings {
        id: prefs
        category: "discover"
        property bool videoOnly: false
        property bool releasedOnly: true
    }
    readonly property string filterQuery: "video=" + prefs.videoOnly + "&released=" + prefs.releasedOnly
    function setFilter(name, on) {
        prefs[name] = on
        if (browsing) { browseItems = []; browsePage = 1; browseDone = false; more() }
        else reload()
    }

    function reload() {
        rows = null
        Async.get(App.m, "/api/discover?" + filterQuery, r => rows = r || [], e => { rows = []; Async.onError(e) })
        Async.get(App.m, "/api/discover/genres", g => genres = g || [], () => {})
    }
    Component.onCompleted: if (App.m && App.m.signedIn) reload()
    onQueryChanged: searchTimer.restart()
    Timer {
        id: searchTimer
        interval: 350
        onTriggered: {
            const q = dv.query.trim()
            if (q.length < 2) { dv.results = null; return }
            Async.get(App.m, "/api/discover/search?q=" + encodeURIComponent(q), r => { if (q === dv.query.trim()) dv.results = r || [] })
        }
    }

    // ---- what the cards do ----
    function open(it, then) {
        if (it.title_id) { (then === "stream" ? streamTitle : openTitle)(it.title_id); return }
        if (App.role === "kid" || App.role === "guest") { Async.onError("Ask a grown-up for this one."); return }
        Async.send(App.m, "POST", "/api/discover/open", { kind: it.kind, tmdb_id: it.tmdb_id, tvdb_id: it.tvdb_id, imdb_id: it.imdb_id },
                   id => (then === "stream" ? streamTitle : openTitle)(id))
    }
    function add(it) {
        if (it.kind === "series") {
            watchSheet.item = it
            watchSheet.open()
            return
        }
        submitAdd(it, "")
    }
    function submitAdd(it, monitor) {
        const req = { title_id: it.title_id, kind: it.kind, tmdb_id: it.tmdb_id, tvdb_id: it.tvdb_id, imdb_id: it.imdb_id,
                      name: it.name, year: it.year, poster: it.poster, overview: it.overview || "", monitor: monitor }
        Async.send(App.m, "POST", "/api/requests", req, () => {
            mark(it, "requested")
            const labels = { all: "all seasons", latest: "current season", future: "upcoming episodes" }
            const scope = labels[monitor] || ""
            if (App.role === "owner") {
                if (monitor === "future") App.toast("Watching upcoming episodes of " + it.name + ": Matinee will download new episodes as they air.")
                else if (scope) App.toast("Added " + it.name + " (" + scope + "): Matinee is looking for it.")
                else App.toast("Added " + it.name + ": Matinee is looking for it.")
            } else {
                App.toast(scope ? ("Requested " + it.name + " (" + scope + ").") : ("Asked for " + it.name + "."))
            }
        })
    }
    function watch(it) {
        const entry = { kind: it.kind, title_id: it.title_id, tmdb_id: it.tmdb_id, tvdb_id: it.tvdb_id, imdb_id: it.imdb_id, name: it.name, year: it.year, poster: it.poster }
        if (it.on_watchlist && it.title_id) Async.send(App.m, "DELETE", "/api/watchlist/title/" + it.title_id, null, () => markList(it, false))
        else if (!it.on_watchlist) Async.send(App.m, "POST", "/api/watchlist", entry, () => markList(it, true))
    }
    // Change one item everywhere it shows (the models are plain arrays).
    function patched(list, it, f) { return (list || []).map(x => x.name === it.name && x.year === it.year && x.kind === it.kind ? Object.assign({}, x, f) : x) }
    function mark(it, status) { apply(it, { status: status }) }
    function markList(it, on) { apply(it, { on_watchlist: on }) }
    function apply(it, f) {
        if (rows) rows = rows.map(r => Object.assign({}, r, { items: patched(r.items, it, f) }))
        if (results) results = patched(results, it, f)
        if (browseItems.length) browseItems = patched(browseItems, it, f)
    }

    // ---- a whole row ----
    function browse(key, title) {
        browsing = { key: key, title: title }
        browseGenre = ""
        browseItems = []
        browsePage = 1
        browseDone = false
        more()
        if (!genres.length) Async.get(App.m, "/api/discover/genres", g => genres = g || [])
    }
    function more() {
        if (!browsing || browseLoading || browseDone) return
        browseLoading = true
        const key = browsing.key, page = browsePage, genre = browseGenre, filters = filterQuery
        Async.get(App.m, "/api/discover/row/" + key + "?page=" + page + "&genre=" + encodeURIComponent(genre) + "&" + filters, r => {
            browseLoading = false
            if (!browsing || browsing.key !== key || browseGenre !== genre || filterQuery !== filters) return
            const fresh = (r || []).filter(m => !browseItems.some(x => x.name === m.name && x.year === m.year))
            if (!fresh.length) browseDone = true
            browseItems = browseItems.concat(fresh)
            browsePage = page + 1
            Qt.callLater(grid.check)
        }, e => { browseLoading = false; browseDone = true; Async.onError(e) })
    }
    // A genre from the bar at the top: its popular movies (or shows).
    function browseGenreOf(g, shows) {
        browsing = { key: shows ? "popular_series" : "popular_movies", title: g, genre: true }
        browseGenre = g
        browseItems = []
        browsePage = 1
        browseDone = false
        more()
    }
    function setGenre(g) { if (browsing && browsing.genre) browsing = Object.assign({}, browsing, { title: g || "Everything popular" }); browseGenre = g; browseItems = []; browsePage = 1; browseDone = false; more() }

    // ---- the page: rows (or search results) ----
    ListView {
        id: list
        anchors.fill: parent
        visible: dv.browsing === null
        topMargin: 18
        bottomMargin: 30
        spacing: 26
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        // Genres, across the top (hidden while searching).
        header: Item {
            width: list.width
            height: dv.results === null && dv.genres.length ? genreBar.height + 18 : 0
            visible: height > 0
            Row {
                id: headToggles
                x: 24
                spacing: 8
                FilterToggle { name: "releasedOnly"; label: "Released only"; tip: "Leave out movies and shows that aren't out yet" }
                FilterToggle { name: "videoOnly"; label: "On video only"; tip: "Only movies already out on digital or disc (shows stay)" }
            }
            ListView {
                id: genreBar
                x: headToggles.x + headToggles.width + 10
                width: parent.width - x - 24
                height: Theme.controlHeight + 4
                orientation: ListView.Horizontal
                spacing: 8
                clip: true
                model: dv.genres
                delegate: AbstractButton {
                    id: gchip
                    required property var modelData
                    height: Theme.controlHeight
                    width: gText.implicitWidth + 28
                    hoverEnabled: true
                    background: Rectangle {
                        radius: height / 2
                        color: gchip.down ? Theme.accent : gchip.hovered ? Qt.rgba(0.75, 0.09, 0.18, 0.35) : Theme.field
                        border.width: 1
                        border.color: gchip.hovered ? Qt.rgba(0.88, 0.14, 0.25, 0.6) : "transparent"
                    }
                    contentItem: GLabel { id: gText; text: gchip.modelData; horizontalAlignment: Text.AlignHCenter; color: "white"; font.weight: Font.DemiBold }
                    onClicked: dv.browseGenreOf(gchip.modelData, false)
                    GTip { visible: gchip.hovered; text: "Popular " + gchip.modelData.toLowerCase() + " movies and shows" }
                }
                KineticWheel { flickable: genreBar; horizontal: true }
            }
            RowArrows { flickable: genreBar; buttonSize: Theme.controlHeight }
        }
        model: dv.results !== null ? [{ key: "results", title: dv.results.length ? "Results for “" + dv.query.trim() + "”" : "Nothing found for “" + dv.query.trim() + "”", items: dv.results }]
             : (dv.rows || [])
        delegate: Column {
            id: rowDel
            required property int index
            required property var modelData
            property bool everMounted: index < 4
            property bool mounted: everMounted || (index * 300 <= list.contentY + list.height + 400)
            onMountedChanged: if (mounted) { everMounted = true; mounted = true }
            width: list.width
            spacing: 10
            Row {
                x: 24
                spacing: 12
                GLabel { text: modelData.title; font.pixelSize: Theme.title; font.weight: Font.Bold; anchors.verticalCenter: parent.verticalCenter }
                GButton {
                    visible: modelData.key !== "results"
                    text: "See all ›"
                    tint: Theme.fgSecondary
                    tip: "Everything in this row, with a genre filter"
                    onClicked: dv.browse(modelData.key, modelData.title)
                }
            }
            Item {
                width: parent.width
                height: rowList.height
                ListView {
                    id: rowList
                    width: parent.width
                    height: Math.round(150 * Theme.pt * 1.5) + 12
                    orientation: ListView.Horizontal
                    spacing: 14
                    leftMargin: 24
                    rightMargin: 24
                    topMargin: 6
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: rowDel.everMounted ? modelData.items : []
                    delegate: DiscoverCard {
                        required property var modelData
                        item: modelData
                        onOpen: it => dv.open(it, "")
                        onStream: it => dv.open(it, "stream")
                        onAdd: it => dv.add(it)
                        onWatchlist: it => dv.watch(it)
                    }
                    KineticWheel { flickable: rowList; horizontal: true; notch: Math.round(160 * Theme.pt) }
                }
                RowArrows { flickable: rowList }
            }
        }
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
        KineticWheel { flickable: list; notch: 120 }
    }
    // Skeletons while the rows load.
    Column {
        visible: dv.rows === null && dv.results === null && dv.browsing === null
        x: 24; y: 24
        spacing: 30
        Repeater {
            model: 3
            Column {
                spacing: 12
                Rectangle { width: 160; height: 18; radius: 6; color: Theme.card }
                Row {
                    spacing: 14
                    Repeater { model: 7; Rectangle { width: Math.round(150 * Theme.pt); height: width * 1.5; radius: 10; color: Theme.card; opacity: 0.8 } }
                }
            }
        }
    }

    // ---- a whole row as a grid ----
    Item {
        anchors.fill: parent
        visible: dv.browsing !== null
        Row {
            id: browseBar
            x: 16; y: 12
            spacing: 10
            GButton { iconName: "go-previous"; flat: false; tip: "Back to Discover"; onClicked: dv.browsing = null }
            GLabel { text: dv.browsing ? dv.browsing.title : ""; font.pixelSize: Theme.title; font.bold: true; anchors.verticalCenter: parent.verticalCenter }
            Segmented {
                visible: dv.browsing !== null && dv.browsing.genre === true
                anchors.verticalCenter: parent.verticalCenter
                model: [{ text: "Movies", tip: "Popular movies in this genre" }, { text: "Shows", tip: "Popular shows in this genre" }]
                current: dv.browsing && dv.browsing.key === "popular_series" ? 1 : 0
                onPicked: i => dv.browseGenreOf(dv.browseGenre, i === 1)
            }
            FilterToggle { anchors.verticalCenter: parent.verticalCenter; name: "releasedOnly"; label: "Released only"; tip: "Leave out movies and shows that aren't out yet" }
            FilterToggle { anchors.verticalCenter: parent.verticalCenter; name: "videoOnly"; label: "On video only"; tip: "Only movies already out on digital or disc (shows stay)" }
        }
        ListView {
            id: chips
            anchors.top: browseBar.bottom
            anchors.topMargin: 10
            x: 16
            width: parent.width - 32
            height: Theme.controlHeight + 4
            orientation: ListView.Horizontal
            spacing: 6
            clip: true
            model: [""].concat(dv.genres)
            delegate: AbstractButton {
                required property var modelData
                height: Theme.controlHeight
                width: chipText.implicitWidth + 24
                readonly property bool on: dv.browseGenre === modelData
                background: Rectangle { radius: height / 2; color: parent.on ? Theme.accent : (parent.hovered ? Theme.pressed : Theme.field) }
                contentItem: GLabel { id: chipText; text: modelData || "All"; horizontalAlignment: Text.AlignHCenter; color: "white" }
                onClicked: dv.setGenre(modelData)
            }
            KineticWheel { flickable: chips; horizontal: true }
        }
        RowArrows { flickable: chips; buttonSize: Theme.controlHeight }
        GridView {
            id: grid
            anchors.top: chips.bottom
            anchors.topMargin: 12
            anchors.bottom: parent.bottom
            width: parent.width
            clip: true
            readonly property int columns: Math.max(1, Math.floor((width - 32) / Math.round(166 * Theme.pt)))
            cellWidth: Math.floor((width - 32) / columns)
            cellHeight: Math.round((cellWidth - 16) * 1.5) + 16
            leftMargin: 16
            bottomMargin: 24
            model: dv.browseItems
            delegate: Item {
                required property var modelData
                width: grid.cellWidth
                height: grid.cellHeight
                DiscoverCard {
                    anchors.horizontalCenter: parent.horizontalCenter
                    posterWidth: grid.cellWidth - 16
                    item: parent.modelData
                    onOpen: it => dv.open(it, "")
                    onStream: it => dv.open(it, "stream")
                    onAdd: it => dv.add(it)
                    onWatchlist: it => dv.watch(it)
                }
            }
            // Within a screen of the end: the next page. Also as pages
            // arrive or the window grows: a page that doesn't fill a wide
            // window gave no scrollbar, so it never loaded more (a genre's
            // 2,000 shows looked like 20).
            function check() { if (dv.browsing && contentY + height > contentHeight - height) dv.more() }
            onContentYChanged: check()
            onContentHeightChanged: Qt.callLater(check)
            onHeightChanged: Qt.callLater(check)
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            KineticWheel { flickable: grid; notch: 120 }
        }
        BusyDots { anchors.horizontalCenter: parent.horizontalCenter; anchors.bottom: parent.bottom; anchors.bottomMargin: 12; running: dv.browseLoading }
    }

    Sheet {
        id: watchSheet
        property var item: null
        title: (App.role === "owner" ? "Watch & Download " : "Request ") + (item ? item.name : "")
        message: "Choose which episodes Matinee should watch for and download."
        onClosed: item = null
        WatchOption {
            heading: "All Seasons"
            detail: "Download every season and automatically get new episodes"
            onClicked: { const it = watchSheet.item; watchSheet.close(); if (it) dv.submitAdd(it, "all") }
        }
        WatchOption {
            heading: "Current Season"
            detail: "Download the current season and automatically get new episodes"
            onClicked: { const it = watchSheet.item; watchSheet.close(); if (it) dv.submitAdd(it, "latest") }
        }
        WatchOption {
            heading: "Upcoming Episodes (Starting Now)"
            detail: "Only watch for and download new episodes from now on"
            onClicked: { const it = watchSheet.item; watchSheet.close(); if (it) dv.submitAdd(it, "future") }
        }
        buttons: [
            PushButton { text: "Cancel"; onClicked: watchSheet.close() }
        ]
    }

    component WatchOption: AbstractButton {
        id: wo
        property string heading: ""
        property string detail: ""
        width: parent ? parent.width : 380
        height: woCol.implicitHeight + 20
        hoverEnabled: true
        background: Rectangle {
            radius: Theme.radius + 2
            color: wo.down ? Theme.pressed
                 : wo.hovered ? Qt.rgba(Theme.accent.r, Theme.accent.g, Theme.accent.b, 0.22)
                 : Theme.field
            border.width: 1
            border.color: wo.hovered ? Qt.rgba(Theme.accent.r, Theme.accent.g, Theme.accent.b, 0.6) : Qt.rgba(1, 1, 1, 0.08)
            Behavior on color { ColorAnimation { duration: 90 } }
        }
        Column {
            id: woCol
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 14
            anchors.rightMargin: 14
            anchors.verticalCenter: parent.verticalCenter
            spacing: 3
            GLabel {
                width: parent.width
                text: wo.heading
                font.bold: true
                color: Theme.fg
                wrapMode: Text.Wrap
                elide: Text.ElideNone
            }
            GLabel {
                width: parent.width
                text: wo.detail
                font.pixelSize: Theme.small
                color: Theme.fgSecondary
                wrapMode: Text.Wrap
                elide: Text.ElideNone
            }
        }
    }

    // A filter: a chip that stays lit while on.
    component FilterToggle: AbstractButton {
        id: vt
        property string name
        property string label
        property string tip
        height: Theme.controlHeight
        width: vtText.implicitWidth + 28
        hoverEnabled: true
        checked: prefs[name]
        onClicked: dv.setFilter(name, !prefs[name])
        background: Rectangle {
            radius: height / 2
            color: vt.checked ? Qt.rgba(0.05, 0.58, 0.53, 0.95) : vt.hovered ? Theme.pressed : Theme.field
            border.width: 1
            border.color: vt.checked ? Qt.rgba(0.2, 0.75, 0.68, 0.9) : "transparent"
        }
        contentItem: GLabel { id: vtText; text: (vt.checked ? "✓ " : "") + vt.label; horizontalAlignment: Text.AlignHCenter; color: "white"; font.weight: Font.DemiBold }
        GTip { visible: vt.hovered; text: vt.tip }
    }
}
