import QtQuick
import QtQuick.Controls.Basic

// An episode in a title's list: number, name, air date, how far you got;
// click (or the Play button) to play it.
Rectangle {
    id: r
    property var ep: ({})
    signal play(var ep)
    signal playFromStart(var ep)
    signal stream(var ep)
    property bool canStream: false
    readonly property bool playable: !!ep.file && ep.file.present !== false
    readonly property real frac: ep.runtime > 0 && ep.position > 0 ? Math.min(1, ep.position / (ep.runtime * 60)) : 0
    height: Math.max(Math.round(56 * Theme.pt), col.implicitHeight + 16)
    radius: Theme.radius
    color: hover.hovered && playable ? Theme.hover : "transparent"
    HoverHandler { id: hover; cursorShape: r.playable ? Qt.PointingHandCursor : Qt.ArrowCursor }
    TapHandler { enabled: r.playable; onTapped: r.play(r.ep) }

    GLabel {
        id: num
        x: 10
        width: Math.round(34 * Theme.pt)
        anchors.verticalCenter: parent.verticalCenter
        text: r.ep.number
        horizontalAlignment: Text.AlignRight
        color: Theme.fgSecondary
        font.pixelSize: Theme.title
    }
    Column {
        id: col
        anchors.left: num.right
        anchors.leftMargin: 16
        anchors.right: side.left
        anchors.rightMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        spacing: 3
        GLabel {
            width: parent.width
            text: r.ep.name || ("Episode " + r.ep.number)
            font.weight: Font.Medium
            color: r.playable ? Theme.fg : Theme.fgSecondary
        }
        GLabel {
            width: parent.width
            visible: text !== ""
            text: r.ep.overview || ""
            color: Theme.fgSecondary
            font.pixelSize: Theme.small
            maximumLineCount: 2
            wrapMode: Text.Wrap
        }
        Rectangle {
            visible: r.frac > 0 && !r.ep.played
            width: Math.min(parent.width, 220)
            height: 3
            radius: 1.5
            color: Theme.field
            Rectangle { width: parent.width * r.frac; height: parent.height; radius: 1.5; color: Theme.blue }
        }
    }
    Row {
        id: side
        anchors.right: parent.right
        anchors.rightMargin: 10
        anchors.verticalCenter: parent.verticalCenter
        spacing: 10
        GLabel {
            anchors.verticalCenter: parent.verticalCenter
            color: Theme.fgSecondary
            font.pixelSize: Theme.small
            text: [r.ep.air_date ? Qt.formatDate(new Date(r.ep.air_date + "T12:00:00"), "d MMM yyyy") : "", App.duration(r.ep.runtime)].filter(x => x).join("  ·  ")
        }
        GLabel {
            anchors.verticalCenter: parent.verticalCenter
            visible: r.ep.played === true
            text: "✓"
            color: Theme.accent
            font.bold: true
        }
        GButton {
            visible: r.playable && hover.hovered && r.frac > 0 && !r.ep.played
            iconName: "media-skip-backward"
            tip: "Play from the start"
            onClicked: r.playFromStart(r.ep)
        }
        GButton {
            visible: r.playable
            iconName: "media-playback-start"
            tip: r.frac > 0 && !r.ep.played ? "Resume" : "Play"
            onClicked: r.play(r.ep)
        }
        GButton {
            visible: r.canStream
            iconName: "network-wireless|media-playback-start"
            text: r.playable ? "" : "Stream"
            tip: r.playable ? "Other releases: stream or download" : "Stream it from your indexers (nothing is saved on the drive)"
            onClicked: r.stream(r.ep)
        }
        GLabel {
            visible: !r.playable && !r.canStream
            anchors.verticalCenter: parent.verticalCenter
            text: "Not on the drive"
            color: Theme.fgTertiary
            font.pixelSize: Theme.small
        }
    }
}
