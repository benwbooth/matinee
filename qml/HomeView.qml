import QtQuick
import QtQuick.Controls.Basic

// Home: Continue Watching, Up Next, recently added and the rest of the
// server's rows (GET /api/library/home), each a sideways row of posters.
Item {
    id: home
    signal open(var item)
    signal play(var item)
    signal signInWanted()
    property bool signedIn: true
    // Checking the saved sign-in with the server at startup.
    property bool signingIn: false
    property var rows: []
    // The banner: the first title you're in the middle of (with a backdrop),
    // else the newest one.
    readonly property var featured: {
        for (const key of ["continue", "next", "recent"]) {
            const r = rows.find(x => x.key === key)
            const it = r ? r.items.find(i => i.fanart) : null
            if (it) return it
        }
        for (const r of rows) { const it = r.items.find(i => i.fanart); if (it) return it }
        return null
    }
    readonly property string featuredWhy: {
        if (!featured) return ""
        for (const r of rows) if (r.items.indexOf(featured) >= 0) return r.title
        return ""
    }
    property bool loading: false
    property string error: ""

    // Something was watched or marked (here or on another device): new rows,
    // keeping the scroll position.
    Connections { target: App; function onWatchRevChanged() { home.reload(true) } }
    onSignedInChanged: if (signedIn) App.followWatch()
    Component.onCompleted: if (signedIn && App.m && App.m.signedIn) App.followWatch()
    function reload(quiet) {
        App.followWatch()
        if (quiet !== true) loading = true
        Async.get(App.m, "/api/library/home", r => {
            rows = (r || []).filter(x => x.items && x.items.length); loading = false; error = ""
            // The banner grew in above where the list was: show it.
            if (quiet !== true) Qt.callLater(list.positionViewAtBeginning)
        },
                  e => { loading = false; error = e })
    }

    ListView {
        id: list
        anchors.fill: parent
        topMargin: 20
        bottomMargin: 30
        spacing: 28
        clip: true
        model: home.rows
        boundsBehavior: Flickable.StopAtBounds
        // The featured title: what you're in the middle of, else the newest.
        header: Item {
            width: list.width
            readonly property var item: home.featured
            height: item ? Math.round(Math.min(list.width * 0.42, 460)) + 40 : 0
            visible: item !== null
            Rectangle {
                id: hero
                x: 24
                y: 16
                width: parent.width - 48
                height: parent.height - 40
                radius: 14
                color: Theme.card
                clip: true
                layer.enabled: true
                Image {
                    anchors.fill: parent
                    source: hero.parent.item ? App.img(hero.parent.item.fanart, 1280) : ""
                    sourceSize.width: 1280
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                    opacity: status === Image.Ready ? 1 : 0
                    Behavior on opacity { NumberAnimation { duration: 300 } }
                }
                Rectangle {
                    anchors.fill: parent
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0.0; color: Qt.rgba(0.04, 0.04, 0.06, 0.96) }
                        GradientStop { position: 0.45; color: Qt.rgba(0.04, 0.04, 0.06, 0.7) }
                        GradientStop { position: 1.0; color: Qt.rgba(0.04, 0.04, 0.06, 0.05) }
                    }
                }
                Rectangle {
                    anchors.fill: parent
                    gradient: Gradient {
                        GradientStop { position: 0.55; color: "transparent" }
                        GradientStop { position: 1.0; color: Qt.rgba(0.04, 0.04, 0.06, 0.85) }
                    }
                }
                Rectangle { anchors.fill: parent; radius: 14; color: "transparent"; border.width: 1; border.color: Qt.rgba(1, 1, 1, 0.08) }
                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: 36
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(parent.width * 0.5, 560)
                    spacing: 12
                    GLabel {
                        text: home.featuredWhy
                        color: Theme.blue
                        font.pixelSize: Theme.small
                        font.weight: Font.DemiBold
                        font.letterSpacing: 1.2
                        font.capitalization: Font.AllUppercase
                    }
                    GLabel {
                        width: parent.width
                        text: hero.parent.item ? hero.parent.item.title : ""
                        font.pixelSize: Math.round(Theme.large * 1.9)
                        font.weight: Font.Black
                        wrapMode: Text.Wrap
                        elide: Text.ElideNone
                        maximumLineCount: 2
                    }
                    GLabel {
                        width: parent.width
                        visible: text !== ""
                        text: hero.parent.item ? [hero.parent.item.subtitle, hero.parent.item.year, hero.parent.item.certification,
                                                  hero.parent.item.rating ? "★ " + Number(hero.parent.item.rating).toFixed(1) : ""].filter(x => x).join("  ·  ") : ""
                        color: Theme.fgSecondary
                    }
                    Row {
                        spacing: 10
                        PushButton {
                            primary: true
                            visible: hero.parent.item !== null && hero.parent.item.playable === true
                            text: "▶  " + (hero.parent.item && hero.parent.item.position ? "Resume" : "Play")
                            tip: "Play it now"
                            onClicked: home.play(hero.parent.item)
                        }
                        PushButton {
                            text: "More Info"
                            tip: "Its page: episodes, details, other ways to watch"
                            onClicked: home.open(hero.parent.item)
                        }
                    }
                }
            }
        }
        delegate: PosterRow {
            required property var modelData
            width: list.width
            row: modelData
            onOpen: i => home.open(i)
            onPlay: i => home.play(i)
        }
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
        KineticWheel { flickable: list; notch: 120 }
    }
    Column {
        anchors.centerIn: parent
        spacing: 12
        visible: !home.loading && !home.signingIn && home.rows.length === 0
        GLabel {
            anchors.horizontalCenter: parent.horizontalCenter
            text: !home.signedIn ? "You're not signed in." : home.error ? "Matinee couldn't load Home." : "Nothing here yet."
            font.pixelSize: Theme.title
        }
        GLabel {
            anchors.horizontalCenter: parent.horizontalCenter
            text: !home.signedIn ? "Sign in to your Matinee server to see your library." : (home.error || "Titles show up here once the library has some.")
            color: Theme.fgSecondary
        }
        PushButton { anchors.horizontalCenter: parent.horizontalCenter; visible: home.signedIn && home.error !== ""; text: "Try Again"; onClicked: home.reload() }
        PushButton { anchors.horizontalCenter: parent.horizontalCenter; visible: !home.signedIn; primary: true; text: "Sign In…"; onClicked: home.signInWanted() }
    }
    BusyDots { anchors.centerIn: parent; running: (home.loading || home.signingIn) && home.rows.length === 0 }
    GLabel {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.verticalCenter: parent.verticalCenter
        anchors.verticalCenterOffset: 40
        visible: home.signingIn && home.rows.length === 0
        text: "Signing in…"
        color: Theme.fgSecondary
    }
}
