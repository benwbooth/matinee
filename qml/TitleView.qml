import QtQuick
import QtQuick.Controls.Basic

// A title's page: the backdrop, poster, what it's about, Play / Resume,
// and for shows the seasons and their episodes (GET /api/titles/{id}).
Item {
    id: tv
    property int titleId: 0
    property var detail: null
    // Cast, makers, ratings, where to watch (GET /api/titles/{id}/about).
    property var about: null
    property int season: -1
    signal play(var req)          // {title_id} or {episode_id}, start null = resume
    signal back()
    signal sources(var target)    // {title_id, episode_id, label}: the release picker
    // Opened with Stream (from Discover): the releases straight away.
    property bool autoStream: false
    readonly property bool grownUp: App.role === "owner" || App.role === "adult"
    // Wide enough for the streams beside the details (Stremio's layout).
    readonly property bool sidePanel: grownUp && width >= 940
    readonly property int panelWidth: sidePanel ? Math.round(Math.min(420, width * 0.36)) : 0
    // The episode whose streams the panel shows (shows): the one picked, else
    // the next one on the drive, else the next aired one to watch (a show
    // streamed with nothing on the drive: after watching E1 and coming back
    // the panel was empty, as only episodes with files counted).
    property var streamEpisode: null
    readonly property var streamNext: {
        if (!detail) return null
        const today = new Date().toISOString().slice(0, 10)
        const aired = (detail.episodes || []).filter(e => e.season > 0 && (!e.air_date || e.air_date <= today))
        return aired.find(e => e.position > 0) || aired.find(e => !e.played) || aired[aired.length - 1] || null
    }
    // The next episode to watch (watched marks alone, whether on the drive or
    // not): in-progress first, else the episode right after the furthest
    // watched one, else the first unwatched.
    readonly property var upNextEpisode: {
        if (!detail || !isShow) return null
        const eps = (detail.episodes || []).filter(e => e.season > 0)
        const inProg = eps.find(e => e.position > 0 && !e.played)
        if (inProg) return inProg
        let lastWatched = -1
        for (let i = 0; i < eps.length; i++) if (eps[i].played) lastWatched = i
        for (let i = lastWatched + 1; i < eps.length; i++) if (!eps[i].played) return eps[i]
        return eps.find(e => !e.played) || null
    }
    readonly property var streamTarget: {
        if (!detail || !grownUp) return null
        if (!isShow) return { title_id: titleId, label: card.title + (card.year ? " (" + card.year + ")" : ""), onDrive: hasFile, file: (detail && (detail.files || []).find(f => f.present)) || null }
        const onDrive = nextEpisode && (nextEpisode.position > 0 || !nextEpisode.played) ? nextEpisode : null
        const e = streamEpisode || onDrive || streamNext
        if (!e) return null
        return { title_id: titleId, episode_id: e.id, label: App.episodeCode(e.season, e.number) + (e.name ? " · " + e.name : ""), onDrive: !!e.file && e.file.present !== false, file: e.file && e.file.present !== false ? e.file : null }
    }

    property int restoreSeason: -1
    function load() {
        detail = null
        about = null
        if (titleId) { const aid = titleId; Async.get(App.m, "/api/titles/" + aid + "/about", a => { if (aid === tv.titleId) tv.about = a }, () => {}) }
        streamEpisode = null
        if (!titleId) return
        const id = titleId
        Async.get(App.m, "/api/titles/" + id, d => {
            if (id !== titleId) return
            detail = d
            // The season to show: where this person is, else the first.
            const eps = d.episodes || []
            const there = eps.filter(e => e.file && e.file.present !== false && e.season > 0)
            const next = there.find(e => !e.played) || there[there.length - 1]
            // The season picked before a restart (Main's session), once.
            if (restoreSeason !== -1 && seasons.indexOf(restoreSeason) >= 0) season = restoreSeason
            else season = next ? next.season : (seasons.length ? seasons[0] : -1)
            restoreSeason = -1
            if (autoStream && d.card.kind === "movie" && grownUp) { autoStream = false; streamMovie() }
        })
    }
    onTitleIdChanged: load()
    // Watched marks and resume points again, keeping the season and scroll
    // (something was watched or marked, here or on another device).
    function refresh() {
        if (!titleId || !detail) return
        const id = titleId
        Async.get(App.m, "/api/titles/" + id, d => { if (id === titleId) detail = d }, () => {})
    }
    Connections { target: App; function onWatchRevChanged() { tv.refresh() } }
    // The owner's episode actions (EpisodeRow's ⋯ menu): search now (a line
    // saying what it got; the full results panel was too much), or delete the file (asked first: with no recycle bin it's gone for good),
    // optionally blocklisting that release and searching for another.
    // `e` null: the movie (the ⋯ beside its buttons).
    function manageEpisode(e, action) {
        const code = e ? App.episodeCode(e.season, e.number) : (card.title || "")
        if (action === "search") {
            // A line saying what it got; a download opens the downloads strip.
            App.toast("Searching for " + code + "…")
            Async.send(App.m, "POST", "/api/acquire/search-now", { title_id: titleId, episode_ids: e ? [e.id] : [] }, r => {
                if (r.took) { App.toast(code + ": downloading " + r.took); App.downloadsOpen() }
                else App.toast(code + ": " + r.message)
                tv.refresh()
            }, err => App.toast(code + ": the search failed: " + err, true))
            return
        }
        deleteSheet.ep = e
        deleteSheet.replace = action === "replace"
        deleteSheet.open()
    }
    Sheet {
        id: deleteSheet
        property var ep: null
        property bool replace: false
        readonly property string name: ep ? App.episodeCode(ep.season, ep.number) : (tv.card.title || "")
        title: (replace ? "Replace " : "Delete ") + name + "?"
        message: replace
            ? "Its file is deleted from the drive, that release is never downloaded again, and Matinee looks for another one now."
            : "Its file is deleted from the drive. Matinee will download it again on its own unless you stop following " + (ep ? "this episode." : "this movie.")
        buttons: [
            PushButton { text: "Cancel"; onClicked: deleteSheet.close() },
            PushButton {
                primary: true
                text: deleteSheet.replace ? "Delete and Find Another" : "Delete"
                onClicked: {
                    const e = deleteSheet.ep, replace = deleteSheet.replace, code = deleteSheet.name
                    deleteSheet.close()
                    const body = e ? { episode_id: e.id, blocklist: replace, search: replace } : { title_id: tv.titleId, blocklist: replace, search: replace }
                    Async.send(App.m, "POST", "/api/acquire/delete-file", body, r => { App.toast(code + ": " + r.message); if (replace) App.downloadsOpen(); tv.refresh() }, err => App.toast(err, true))
                }
            }
        ]
    }
    AppMenu {
        id: watchMenu
        flat: true
        accent: Theme.accent
        dark: Theme.dark
        popupType: Popup.Item
        model: [{ title: "Watch", items: [
            { id: "all", text: "All Seasons", icon: "download|folder-download", checkable: tv.detail !== null && tv.detail.monitored, checked: tv.watchMode === "all" },
            { id: "latest", text: tv.currentSeason > 0 ? ("Current Season (Season " + tv.currentSeason + ")") : "Current Season", icon: "go-jump|view-calendar-upcoming-days", checkable: tv.detail !== null && tv.detail.monitored, checked: tv.watchMode === "latest" },
            { id: "future", text: "Upcoming Episodes (Starting Now)", icon: "view-calendar-upcoming-events|clock", checkable: tv.detail !== null && tv.detail.monitored, checked: tv.watchMode === "future" },
            { separator: true, inWindow: tv.detail !== null && tv.detail.monitored && App.role === "owner" },
            { id: "none", text: "Stop Watching", icon: "process-stop|list-remove", inWindow: tv.detail !== null && tv.detail.monitored && App.role === "owner" }
        ] }]
        onTriggered: mode => tv.setWatchMode(mode)
    }
    AppMenu {
        id: movieMenu
        flat: true
        accent: Theme.accent
        dark: Theme.dark
        popupType: Popup.Item
        model: [{ title: "Movie", items: [
            { id: "search", text: "Search for a Better Copy", icon: "edit-find|system-search" },
            { separator: true },
            { id: "replace", text: "Delete and Download Another…", icon: "view-refresh|edit-redo" },
            { id: "delete", text: "Delete File…", icon: "edit-delete|user-trash" }
        ] }]
        onTriggered: id => tv.manageEpisode(null, id)
    }
    // POST /api/watched: {title_id | episode_id, season?, played, up_to?}.
    function mark(body) {
        Async.send(App.m, "POST", "/api/watched", body, () => tv.refresh())
    }
    readonly property bool allWatched: {
        if (!detail) return false
        if (!isShow) return detail.played === true
        const eps = (detail.episodes || []).filter(e => e.season > 0)
        return eps.length > 0 && eps.every(e => e.played)
    }
    readonly property bool seasonWatched: episodes.length > 0 && episodes.every(e => e.played)
    readonly property bool seasonMonitored: detail !== null && detail.monitored && episodes.length > 0 && episodes.every(e => !!e.monitored)
    function toggleSeasonMonitor() {
        if (!detail || tv.season < 0) return
        const next = !tv.seasonMonitored
        const s = tv.season
        const sname = s === 0 ? "Specials" : ("Season " + s)
        Async.send(App.m, "PATCH", "/api/acquire/title/" + tv.titleId + "/season/" + s, { monitored: next, search: next }, () => {
            App.toast(next ? ("Monitoring " + sname + ": Matinee is looking for missing episodes.") : ("Stopped monitoring " + sname + "."))
            tv.refresh()
        }, err => App.toast(err, true))
    }

    readonly property var card: detail ? detail.card : ({})
    readonly property bool isShow: detail !== null && (card.kind === "series" || (detail.episodes || []).length > 0)
    readonly property int currentSeason: {
        if (!detail) return 0
        const eps = (detail.episodes || []).filter(e => e.season > 0)
        if (!eps.length) return 0
        const today = new Date().toISOString().slice(0, 10)
        let airedMax = 0
        let anyMax = 0
        for (let i = 0; i < eps.length; i++) {
            const e = eps[i]
            if (e.season > anyMax) anyMax = e.season
            if (e.air_date && e.air_date <= today && e.season > airedMax) airedMax = e.season
        }
        return airedMax > 0 ? airedMax : anyMax
    }
    readonly property string watchMode: {
        if (!detail || !detail.monitored) return ""
        const eps = (detail.episodes || []).filter(e => e.season > 0)
        if (eps.length === 0) return "all"
        const monEps = eps.filter(e => !!e.monitored)
        if (monEps.length === eps.length) return "all"
        const cur = tv.currentSeason
        if (monEps.length > 0 && monEps.every(e => e.season >= cur) && eps.filter(e => e.season >= cur).every(e => !!e.monitored)) return "latest"
        const today = new Date().toISOString().slice(0, 10)
        if (monEps.every(e => !e.air_date || e.air_date >= today) && (monEps.length > 0 || detail.monitor_new === "all")) return "future"
        return "custom"
    }
    readonly property string watchLabel: {
        if (watchMode === "all") return "✓ Watching: All Seasons ▾"
        if (watchMode === "latest") return tv.currentSeason > 0 ? ("✓ Watching: Season " + tv.currentSeason + " ▾") : "✓ Watching: Current Season ▾"
        if (watchMode === "future") return "✓ Watching: Upcoming ▾"
        if (watchMode !== "") return "✓ Watching ▾"
        return App.role === "owner" ? "＋ Watch / Download ▾" : "Request ▾"
    }
    readonly property var seasons: {
        if (!detail) return []
        const s = []
        for (const e of detail.episodes || []) if (s.indexOf(e.season) < 0) s.push(e.season)
        s.sort((a, b) => (a === 0) - (b === 0) || a - b)
        return s
    }
    readonly property var episodes: detail ? (detail.episodes || []).filter(e => e.season === season) : []
    // Shows: the episode Play starts (in progress, else the first unwatched with a file).
    readonly property var nextEpisode: {
        if (!detail) return null
        // Only files still on the drive (clean-up keeps a deleted file's record:
        // S02E04, deleted, stayed "next" and highlighted). Everything there
        // watched: the newest one.
        const eps = (detail.episodes || []).filter(e => e.file && e.file.present !== false && e.season > 0)
        return eps.find(e => e.position > 0) || eps.find(e => !e.played) || eps[eps.length - 1] || null
    }
    readonly property bool hasFile: (detail && (detail.files || []).some(f => f.present)) || nextEpisode !== null
    readonly property string playText: {
        if (isShow) {
            if (!nextEpisode) return "Play"
            const code = App.episodeCode(nextEpisode.season, nextEpisode.number)
            return (nextEpisode.position > 0 ? "Resume " : "Play ") + code
        }
        return detail && detail.position > 0 ? "Resume" : "Play"
    }
    function streamMovie() {
        if (!detail || sidePanel) return
        sources({ title_id: titleId, label: card.title + (card.year ? " (" + card.year + ")" : ""), onDrive: hasFile, file: (detail && (detail.files || []).find(f => f.present)) || null })
    }
    function add() {
        Async.send(App.m, "POST", "/api/requests", { title_id: titleId }, () => {
            App.toast(App.role === "owner" ? "Added: Matinee is looking for it." : "Asked.")
            load()
        })
    }
    function setWatchMode(mode) {
        if (!tv.detail) return
        const labels = { all: "all seasons", latest: "current season", future: "upcoming episodes", none: "stopped watching" }
        const label = labels[mode] || mode
        if (!tv.detail.monitored) {
            if (mode === "none") return
            Async.send(App.m, "POST", "/api/requests", { title_id: tv.titleId, monitor: mode }, () => {
                App.toast(App.role === "owner"
                    ? (mode === "future"
                        ? "Watching upcoming episodes: Matinee will download new episodes as they air."
                        : "Added (" + label + "): Matinee is looking for it.")
                    : ("Requested (" + label + ")."))
                tv.load()
            }, err => App.toast(err, true))
        } else {
            Async.send(App.m, "PATCH", "/api/acquire/title/" + tv.titleId, { monitor: mode, search: mode !== "none" }, () => {
                App.toast(mode === "none"
                    ? "Stopped watching " + (tv.card.title || "this show") + "."
                    : mode === "future"
                        ? "Watching upcoming episodes starting now."
                        : "Watching " + label + ": Matinee is looking for missing episodes.")
                tv.refresh()
            }, err => App.toast(err, true))
        }
    }
    function playMain() {
        if (isShow && nextEpisode) play({ episode_id: nextEpisode.id, title_id: titleId })
        else if (!isShow) play({ title_id: titleId })
    }

    // The backdrop, fading into the window.
    Image {
        id: backdrop
        anchors.left: parent.left
        anchors.right: parent.right
        height: Math.min(parent.height * 0.62, width * 0.5625)
        source: App.img(tv.card.fanart, 1280)
        sourceSize.width: 1280
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        opacity: status === Image.Ready ? 0.55 : 0
        Behavior on opacity { NumberAnimation { duration: 240 } }
        Rectangle {
            anchors.fill: parent
            gradient: Gradient {
                GradientStop { position: 0.0; color: Qt.rgba(Theme.window.r, Theme.window.g, Theme.window.b, 0.1) }
                GradientStop { position: 1.0; color: Theme.window }
            }
        }
    }

    Flickable {
        id: flick
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: parent.width - tv.panelWidth
        contentHeight: body.y + body.height + 40
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

        Column {
            id: body
            x: 32
            y: Math.max(40, backdrop.height * 0.45)
            width: flick.width - 64
            spacing: 22

            Row {
                width: parent.width
                spacing: 26
                Rectangle {
                    width: Math.round(190 * Theme.pt)
                    height: Math.round(width * 1.5)
                    radius: Theme.radius + 2
                    color: Theme.field
                    clip: true
                    layer.enabled: true
                    Image {
                        anchors.fill: parent
                        source: App.img(tv.card.poster, 400)
                        sourceSize.width: 400
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                    }
                }
                Column {
                    width: parent.width - Math.round(190 * Theme.pt) - 26
                    spacing: 10
                    anchors.bottom: parent.bottom
                    GLabel {
                        width: parent.width
                        text: tv.card.title || ""
                        font.pixelSize: Math.round(Theme.large * 1.5)
                        font.bold: true
                        wrapMode: Text.Wrap
                        elide: Text.ElideNone
                    }
                    GLabel {
                        width: parent.width
                        color: Theme.fgSecondary
                        wrapMode: Text.Wrap
                        elide: Text.ElideNone
                        text: tv.detail ? [tv.card.year, tv.card.certification, App.duration(tv.detail.runtime),
                                           tv.card.rating ? "★ " + Number(tv.card.rating).toFixed(1) : "",
                                           (tv.detail.genres || []).slice(0, 3).join(", ")].filter(x => x).join("  ·  ") : ""
                    }
                    Flow {
                        width: parent.width
                        spacing: 10
                        PushButton {
                            primary: true
                            visible: tv.hasFile
                            text: "▶  " + tv.playText
                            tip: tv.isShow ? "Play the next episode you haven't watched" : "Play from where you left off"
                            onClicked: tv.playMain()
                        }
                        PushButton {
                            visible: !tv.isShow && tv.detail !== null && tv.detail.position > 0
                            text: "From the Start"
                            tip: "Play from the beginning"
                            onClicked: tv.play({ title_id: tv.titleId, start: 0 })
                        }
                        PushButton {
                            visible: tv.detail !== null && !tv.isShow && tv.grownUp && !tv.sidePanel
                            primary: !tv.hasFile
                            text: tv.hasFile ? "Other Releases" : "▶ Stream"
                            tip: "Releases from your indexers: stream one now or download it"
                            onClicked: tv.streamMovie()
                        }
                        PushButton {
                            visible: tv.detail !== null && !tv.card.locked && (!tv.isShow ? tv.card.kind === "movie" : true)
                            text: tv.allWatched ? "✓ Watched" : "Mark Watched"
                            tip: tv.allWatched ? (tv.isShow ? "All watched: click to mark every episode not watched" : "Watched: click to mark it not watched (its resume point goes too)")
                                               : (tv.isShow ? "Mark every episode watched (not the specials)" : "Mark the movie watched (on all your devices)")
                            onClicked: tv.mark({ title_id: tv.titleId, played: !tv.allWatched })
                        }
                        PushButton {
                            visible: tv.detail !== null && !tv.isShow && !tv.detail.monitored && tv.grownUp && tv.card.kind !== "sports"
                            text: App.role === "owner" ? "＋ Add" : "Request"
                            tip: App.role === "owner" ? "Add it to the library: Matinee watches for it and downloads it" : "Ask for it to be added"
                            onClicked: tv.add()
                        }
                        PushButton {
                            id: watchShowBtn
                            visible: tv.detail !== null && tv.isShow && tv.grownUp && tv.card.kind !== "sports" && (!tv.detail.monitored || App.role === "owner")
                            text: tv.watchLabel
                            tip: tv.detail && tv.detail.monitored
                                ? "Change which episodes Matinee watches for and downloads, or stop watching"
                                : (App.role === "owner"
                                    ? "Choose which episodes Matinee should watch for and download"
                                    : "Choose which episodes to request")
                            onClicked: watchMenu.openBelow(watchShowBtn)
                        }
                        PushButton {
                            visible: tv.isShow && App.role === "owner" && tv.upNextEpisode !== null && (!tv.upNextEpisode.file || tv.upNextEpisode.file.present === false)
                            text: "Search " + (tv.upNextEpisode ? App.episodeCode(tv.upNextEpisode.season, tv.upNextEpisode.number) : "")
                            tip: "Search indexers and download the next episode now"
                            onClicked: tv.manageEpisode(tv.upNextEpisode, "search")
                        }
                        PushButton {
                            visible: tv.detail !== null && !tv.isShow && !tv.hasFile && tv.card.kind === "movie" && App.role === "owner"
                            text: "Search Now"
                            tip: "Search indexers and download this movie now"
                            onClicked: tv.manageEpisode(null, "search")
                        }
                        // The owner's movie actions (only when a file is on the drive;
                        // missing movies have the direct Search Now button above).
                        GButton {
                            id: movieMore
                            visible: tv.detail !== null && !tv.isShow && tv.hasFile && tv.card.kind === "movie" && App.role === "owner"
                            height: Math.round(26 * Theme.pt)
                            flat: false
                            iconName: "view-more-horizontal|application-menu"
                            tip: "Search for a better copy, replace or delete the movie's file"
                            onClicked: movieMenu.openBelow(movieMore)
                        }
                        GLabel {
                            visible: tv.detail !== null && !tv.hasFile && !tv.grownUp
                            height: Math.round(26 * Theme.pt)
                            verticalAlignment: Text.AlignVCenter
                            text: "Not on the drive yet."
                            color: Theme.fgSecondary
                        }
                    }
                }
            }

            GLabel {
                width: Math.min(parent.width, Math.round(760 * Theme.pt))
                visible: text !== ""
                text: tv.detail ? tv.detail.overview : ""
                wrapMode: Text.Wrap
                elide: Text.ElideNone
                lineHeight: 1.2
            }

            // Ratings: IMDb, Rotten Tomatoes, Metacritic, TMDB.
            Flow {
                width: parent.width
                spacing: 8
                visible: tv.about !== null && tv.about.ratings.length > 0
                Repeater {
                    model: tv.about ? tv.about.ratings : []
                    delegate: AbstractButton {
                        required property var modelData
                        height: Math.round(30 * Theme.pt)
                        width: ratingRow.implicitWidth + 20
                        leftPadding: 10
                        rightPadding: 10
                        hoverEnabled: true
                        readonly property color tone: ({ imdb: "#f5c518", rotten_tomatoes: parseInt(modelData.value) >= 60 ? "#fa320a" : "#3fb83f", metacritic: parseInt(modelData.value) >= 61 ? "#66cc33" : parseInt(modelData.value) >= 40 ? "#ffcc33" : "#ff0000", tmdb: "#01b4e4" })[modelData.source] || Theme.blue
                        background: Rectangle { radius: 8; color: Qt.rgba(1, 1, 1, parent.hovered ? 0.12 : 0.07); border.width: 1; border.color: Qt.rgba(1, 1, 1, 0.1) }
                        contentItem: Row {
                            id: ratingRow
                            spacing: 7
                            Rectangle { width: 8; height: 8; radius: 4; color: parent.parent.tone; anchors.verticalCenter: parent.verticalCenter }
                            GLabel { text: modelData.label; color: Theme.fgSecondary; font.pixelSize: Theme.small; anchors.verticalCenter: parent.verticalCenter }
                            GLabel { text: modelData.value; font.bold: true; anchors.verticalCenter: parent.verticalCenter }
                        }
                        onClicked: if (modelData.url) Qt.openUrlExternally(modelData.url)
                        GTip { visible: parent.hovered && !!modelData.url; text: "Open on " + modelData.label }
                    }
                }
            }
            // Who made it.
            GLabel {
                width: Math.min(parent.width, Math.round(760 * Theme.pt))
                visible: text !== ""
                color: Theme.fgSecondary
                wrapMode: Text.Wrap
                elide: Text.ElideNone
                text: {
                    if (!tv.about) return ""
                    const parts = []
                    if (tv.about.network) parts.push((tv.isShow ? "On " : "") + tv.about.network)
                    const makers = tv.about.makers.map(p => p.name)
                    if (makers.length) parts.push((tv.about.makers[0].role === "Creator" ? "Created by " : "Directed by ") + makers.join(", "))
                    if (tv.about.writers.length) parts.push("Written by " + tv.about.writers.slice(0, 4).join(", "))
                    if (tv.about.awards) parts.push(tv.about.awards)
                    return parts.join("   ·   ")
                }
            }
            // Where to watch (TMDB's JustWatch data).
            Column {
                width: parent.width
                spacing: 8
                visible: tv.about !== null && tv.about.providers.length > 0
                Row {
                    spacing: 10
                    GLabel { text: "Where to watch"; font.bold: true; font.pixelSize: Theme.title }
                    GButton {
                        visible: tv.about !== null && !!tv.about.providers_link
                        text: "JustWatch ›"
                        tint: Theme.blue
                        tip: "Every service, with prices, on JustWatch"
                        onClicked: Qt.openUrlExternally(tv.about.providers_link)
                    }
                }
                Flow {
                    width: parent.width
                    spacing: 10
                    Repeater {
                        model: tv.about ? tv.about.providers : []
                        delegate: Column {
                            required property var modelData
                            spacing: 4
                            width: Math.round(64 * Theme.pt)
                            Rectangle {
                                width: Math.round(46 * Theme.pt); height: width; radius: 10
                                anchors.horizontalCenter: parent.horizontalCenter
                                color: Theme.card
                                clip: true
                                layer.enabled: true
                                Image { anchors.fill: parent; source: App.img(modelData.logo, 92); fillMode: Image.PreserveAspectFit; asynchronous: true }
                                HoverHandler { id: provHover }
                                GTip { visible: provHover.hovered; text: modelData.name + " · " + ({ stream: "with a subscription", free: "free", ads: "free with ads", rent: "to rent", buy: "to buy" })[modelData.kind] }
                            }
                            GLabel { width: parent.width; text: ({ stream: "Stream", free: "Free", ads: "Ads", rent: "Rent", buy: "Buy" })[modelData.kind] || ""; color: Theme.fgTertiary; font.pixelSize: Theme.caption; horizontalAlignment: Text.AlignHCenter }
                        }
                    }
                }
            }
            // Cast.
            Column {
                width: parent.width
                spacing: 10
                readonly property var people: tv.about && tv.about.cast.length ? tv.about.cast
                    : (tv.detail ? (tv.detail.credits || []).map(c => ({ name: c.name, role: c.character || c.role, image: c.image })) : [])
                visible: people.length > 0
                GLabel { text: "Cast"; font.bold: true; font.pixelSize: Theme.title }
                Item {
                    width: parent.width
                    // Photo plus two lines of name and two of role.
                    height: Math.round(84 * Theme.pt) + 12 + 4 * Math.ceil(Theme.small * 1.35)
                    ListView {
                        id: castList
                        anchors.fill: parent
                        orientation: ListView.Horizontal
                        spacing: 14
                        clip: true
                        model: parent.parent.people
                        delegate: Column {
                            required property var modelData
                            width: Math.round(96 * Theme.pt)
                            spacing: 6
                            Rectangle {
                                width: Math.round(84 * Theme.pt); height: width; radius: width / 2
                                anchors.horizontalCenter: parent.horizontalCenter
                                color: Theme.card
                                border.width: 1
                                border.color: Qt.rgba(1, 1, 1, 0.1)
                                clip: true
                                layer.enabled: true
                                GLabel {
                                    anchors.centerIn: parent
                                    visible: face.status !== Image.Ready
                                    text: (modelData.name || "").split(" ").map(w => w.charAt(0)).join("").slice(0, 2)
                                    color: Theme.fgSecondary; font.bold: true; font.pixelSize: Theme.title
                                }
                                Image { id: face; anchors.fill: parent; source: modelData.image ? App.img(modelData.image, 185) : ""; fillMode: Image.PreserveAspectCrop; asynchronous: true }
                            }
                            GLabel { width: parent.width; text: modelData.name; font.weight: Font.DemiBold; horizontalAlignment: Text.AlignHCenter; font.pixelSize: Theme.small; wrapMode: Text.Wrap; maximumLineCount: 2 }
                            GLabel { width: parent.width; text: modelData.role || ""; color: Theme.fgSecondary; horizontalAlignment: Text.AlignHCenter; font.pixelSize: Theme.caption; wrapMode: Text.Wrap; maximumLineCount: 2 }
                        }
                        KineticWheel { flickable: castList; horizontal: true; notch: 140 }
                    }
                    RowArrows { flickable: castList; buttonSize: Math.round(34 * Theme.pt) }
                }
            }
            GLabel {
                width: parent.width
                visible: App.role === "owner" && tv.about !== null && tv.about.missing_keys.length > 0
                text: (tv.about && tv.about.missing_keys.indexOf("tmdb") >= 0 ? "A free TMDB key adds every service it streams on (Netflix, Prime Video…). " : "")
                    + (tv.about && tv.about.missing_keys.indexOf("omdb") >= 0 ? "A free OMDb key adds Rotten Tomatoes and Metacritic for shows. " : "")
                    + "Click to get one; it takes a few minutes and is free."
                color: Theme.fgTertiary
                font.pixelSize: Theme.caption
                wrapMode: Text.Wrap
                elide: Text.ElideNone
                font.underline: keyHint.hovered
                HoverHandler { id: keyHint; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: App.keyGuide(tv.about.missing_keys.indexOf("tmdb") >= 0 ? "tmdb" : "omdb", () => tv.load()) }
            }

            // Seasons and episodes.
            Flow {
                width: parent.width
                visible: tv.isShow && tv.seasons.length > 0
                spacing: 12
                GLabel { height: Math.round(26 * Theme.pt); verticalAlignment: Text.AlignVCenter; text: "Season"; font.bold: true; font.pixelSize: Theme.title }
                GCombo {
                    width: Math.round(150 * Theme.pt)
                    model: tv.seasons.map(s => s === 0 ? "Specials" : "Season " + s)
                    currentIndex: tv.seasons.indexOf(tv.season)
                    tip: "Pick a season"
                    onActivated: i => tv.season = tv.seasons[i]
                }
                PushButton {
                    visible: App.role === "owner" && tv.episodes.length > 0 && tv.card.kind !== "sports"
                    text: tv.seasonMonitored ? "✓ Monitoring Season" : "Monitor Season"
                    tip: tv.seasonMonitored
                        ? "Matinee watches and downloads episodes in this season (click to stop)"
                        : "Watch and download every episode in this season"
                    onClicked: tv.toggleSeasonMonitor()
                }
                PushButton {
                    visible: !tv.card.locked && tv.episodes.length > 0
                    text: tv.seasonWatched ? "✓ Watched" : "Mark Season Watched"
                    tip: tv.seasonWatched ? "Mark every episode of this season not watched" : "Mark every episode of this season watched"
                    onClicked: tv.mark({ title_id: tv.titleId, season: tv.season, played: !tv.seasonWatched })
                }
            }
            Column {
                width: parent.width
                visible: tv.isShow
                spacing: 2
                Repeater {
                    model: tv.episodes
                    delegate: EpisodeRow {
                        required property var modelData
                        width: parent.width
                        ep: modelData
                        onPlay: e => tv.play({ episode_id: e.id, title_id: tv.titleId })
                        onPlayFromStart: e => tv.play({ episode_id: e.id, title_id: tv.titleId, start: 0 })
                        canStream: tv.grownUp
                        canMark: !tv.card.locked
                        canManage: App.role === "owner"
                        isUpNext: tv.upNextEpisode !== null && tv.upNextEpisode.id === modelData.id
                        onManage: (e, action) => tv.manageEpisode(e, action)
                        onMark: (e, played, upTo) => tv.mark({ episode_id: e.id, played: played, up_to: upTo })
                        selected: tv.sidePanel && tv.streamTarget !== null && tv.streamTarget.episode_id === modelData.id
                        onPicked: e => { if (tv.sidePanel) tv.streamEpisode = e; else if (e.file && e.file.present !== false) tv.play({ episode_id: e.id, title_id: tv.titleId }) }
                        onStream: e => tv.sidePanel ? (tv.streamEpisode = e) : tv.sources({ episode_id: e.id, title_id: tv.titleId, file: e.file && e.file.present !== false ? e.file : null, label: tv.card.title + " " + App.episodeCode(e.season, e.number) + (e.name ? " · " + e.name : "") })
                    }
                }
            }
        }
        KineticWheel { flickable: flick; notch: 120 }
    }
    // Stremio's layout: the streams beside the details.
    Rectangle {
        visible: tv.sidePanel
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: tv.panelWidth
        color: Qt.rgba(0.05, 0.05, 0.07, 0.94)
        Rectangle { width: 1; height: parent.height; color: Theme.separator }
        StreamsPanel {
            anchors.fill: parent
            anchors.margins: 16
            target: tv.sidePanel ? tv.streamTarget : null
            onStream: req => tv.play(req)
            onPlayFile: req => tv.play({ title_id: req.title_id, episode_id: req.episode_id })
        }
    }
    GButton {
        x: 16; y: 14
        flat: false
        iconName: "go-previous"
        tip: "Back  (Esc)"
        onClicked: tv.back()
    }
    BusyDots { anchors.centerIn: parent; running: tv.detail === null && tv.titleId !== 0 }
}
