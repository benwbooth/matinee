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
    property var rows: []
    property bool loading: false
    property string error: ""

    function reload() {
        loading = true
        Async.get(App.m, "/api/library/home", r => { rows = (r || []).filter(x => x.items && x.items.length); loading = false; error = "" },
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
        delegate: PosterRow {
            required property var modelData
            width: list.width
            row: modelData
            onOpen: i => home.open(i)
            onPlay: i => home.play(i)
        }
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
    }
    Column {
        anchors.centerIn: parent
        spacing: 12
        visible: !home.loading && home.rows.length === 0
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
    BusyDots { anchors.centerIn: parent; running: home.loading && home.rows.length === 0 }
}
