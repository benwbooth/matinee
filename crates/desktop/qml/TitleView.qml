import QtQuick
import QtQuick.Controls.Basic

// A title's page: the backdrop, poster, what it's about, Play / Resume,
// and for shows the seasons and their episodes (GET /api/titles/{id}).
Item {
    id: tv
    property int titleId: 0
    property var detail: null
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
    // The episode whose streams the panel shows (shows).
    property var streamEpisode: null
    readonly property var streamTarget: {
        if (!detail || !grownUp) return null
        if (!isShow) return { title_id: titleId, label: card.title + (card.year ? " (" + card.year + ")" : ""), onDrive: hasFile }
        const e = streamEpisode || nextEpisode
        if (!e) return null
        return { title_id: titleId, episode_id: e.id, label: App.episodeCode(e.season, e.number) + (e.name ? " · " + e.name : ""), onDrive: !!e.file }
    }

    function load() {
        detail = null
        streamEpisode = null
        if (!titleId) return
        const id = titleId
        Async.get(App.m, "/api/titles/" + id, d => {
            if (id !== titleId) return
            detail = d
            // The season to show: where this person is, else the first.
            const eps = d.episodes || []
            const next = eps.find(e => e.file && !e.played && e.season > 0)
            season = next ? next.season : (seasons.length ? seasons[0] : -1)
            if (autoStream && d.card.kind === "movie" && grownUp) { autoStream = false; streamMovie() }
        })
    }
    onTitleIdChanged: load()

    readonly property var card: detail ? detail.card : ({})
    readonly property bool isShow: detail !== null && (detail.episodes || []).length > 0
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
        const eps = (detail.episodes || []).filter(e => e.file && e.season > 0)
        return eps.find(e => e.position > 0 && !e.played) || eps.find(e => !e.played) || eps[0] || null
    }
    readonly property bool hasFile: (detail && (detail.files || []).some(f => f.present)) || nextEpisode !== null
    readonly property string playText: {
        if (isShow) {
            if (!nextEpisode) return "Play"
            const code = App.episodeCode(nextEpisode.season, nextEpisode.number)
            return (nextEpisode.position > 0 ? "Resume " : "Play ") + code
        }
        return detail && detail.position > 0 && !detail.played ? "Resume" : "Play"
    }
    function streamMovie() {
        if (!detail || sidePanel) return
        sources({ title_id: titleId, label: card.title + (card.year ? " (" + card.year + ")" : ""), onDrive: hasFile })
    }
    function add() {
        Async.send(App.m, "POST", "/api/requests", { title_id: titleId }, () => {
            App.toast(App.role === "owner" ? "Added: Matinee is looking for it." : "Asked.")
            load()
        })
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
        contentHeight: body.height + 40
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
                        text: tv.detail ? [tv.card.year, tv.card.certification, App.duration(tv.detail.runtime),
                                           tv.card.rating ? "★ " + Number(tv.card.rating).toFixed(1) : "",
                                           (tv.detail.genres || []).slice(0, 3).join(", ")].filter(x => x).join("  ·  ") : ""
                    }
                    Row {
                        spacing: 10
                        PushButton {
                            primary: true
                            visible: tv.hasFile
                            text: "▶  " + tv.playText
                            tip: tv.isShow ? "Play the next episode you haven't watched" : "Play from where you left off"
                            onClicked: tv.playMain()
                        }
                        PushButton {
                            visible: !tv.isShow && tv.detail !== null && tv.detail.position > 0 && !tv.detail.played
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
                            visible: tv.detail !== null && !tv.detail.monitored && tv.grownUp && tv.card.kind !== "sports"
                            text: App.role === "owner" ? "＋ Add" : "Request"
                            tip: App.role === "owner" ? "Add it to the library: Matinee watches for it and downloads it (new episodes too)" : "Ask for it to be added"
                            onClicked: tv.add()
                        }
                        GLabel {
                            visible: tv.detail !== null && !tv.hasFile && !tv.grownUp
                            anchors.verticalCenter: parent.verticalCenter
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

            // Seasons and episodes.
            Row {
                visible: tv.isShow && tv.seasons.length > 0
                spacing: 12
                GLabel { anchors.verticalCenter: parent.verticalCenter; text: "Season"; font.bold: true; font.pixelSize: Theme.title }
                GCombo {
                    width: Math.round(150 * Theme.pt)
                    model: tv.seasons.map(s => s === 0 ? "Specials" : "Season " + s)
                    currentIndex: tv.seasons.indexOf(tv.season)
                    tip: "Pick a season"
                    onActivated: i => tv.season = tv.seasons[i]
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
                        selected: tv.sidePanel && tv.streamTarget !== null && tv.streamTarget.episode_id === modelData.id
                        onPicked: e => { if (tv.sidePanel) tv.streamEpisode = e; else if (e.file) tv.play({ episode_id: e.id, title_id: tv.titleId }) }
                        onStream: e => tv.sidePanel ? (tv.streamEpisode = e) : tv.sources({ episode_id: e.id, title_id: tv.titleId, label: tv.card.title + " " + App.episodeCode(e.season, e.number) + (e.name ? " · " + e.name : "") })
                    }
                }
            }
        }
    }
    KineticWheel { anchors.fill: flick; flickable: flick; notch: 120 }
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
