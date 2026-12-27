import QtQuick
import QtQuick.Controls.Basic

// The first-run welcome: three steps, then off you go.
Sheet {
    id: w
    property int step: 0
    signal finished()
    readonly property var steps: [
        { icon: "video-x-generic", title: "Welcome to Matinee", text: "Everything in your Matinee library, on this computer: movies, shows and sports, played straight from the server." },
        { icon: "go-home", title: "1. Pick something", text: "Home has what you're watching and what's new. Movies, Shows and Sports have everything else; search with Ctrl+F." },
        { icon: "media-playback-start", title: "2. Watch", text: "Play picks up where you left off, here or on any other device. Space pauses, ← and → jump 10 seconds, C trims black bars." }
    ]
    title: steps[step].title
    closePolicy: Popup.NoAutoClose
    onAboutToShow: step = 0

    Row {
        width: parent.width
        spacing: 16
        GIcon { name: w.steps[w.step].icon; size: 56 }
        GLabel {
            width: parent.width - 72
            anchors.verticalCenter: parent.verticalCenter
            text: w.steps[w.step].text
            wrapMode: Text.Wrap
            elide: Text.ElideNone
        }
    }
    GLabel {
        width: parent.width
        text: "Help is always in the Help menu (F1); hover over anything to see what it does."
        font.pixelSize: Theme.small
        color: Theme.fgSecondary
        wrapMode: Text.Wrap
        elide: Text.ElideNone
    }
    buttons: [
        PushButton { text: "Skip"; visible: w.step < w.steps.length - 1; tip: "Close the tour"; onClicked: { w.close(); w.finished() } },
        PushButton { text: "Back"; visible: w.step > 0; onClicked: w.step-- },
        PushButton {
            primary: true
            text: w.step < w.steps.length - 1 ? "Next" : "Start Watching"
            onClicked: { if (w.step < w.steps.length - 1) w.step++; else { w.close(); w.finished() } }
        }
    ]
}
