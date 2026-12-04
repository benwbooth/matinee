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
    // Clicked (the streams panel shows this episode's streams).
    signal picked(var ep)
    // Watched mark changed by hand; upTo: this and every episode before it.
    signal mark(var ep, bool played, bool upTo)
    property bool canMark: true
    property bool canStream: false
    // The owner's own actions (Sonarr's per-episode ones): "search" a better
    // copy now, "replace" (delete it, never that release again, find another),
    // "delete" the file.
    property bool canManage: false
    signal manage(var ep, string action)
    property bool selected: false
    readonly property bool playable: !!ep.file && ep.file.present !== false
    readonly property real frac: ep.runtime > 0 && ep.position > 0 ? Math.min(1, ep.position / (ep.runtime * 60)) : 0
    height: Math.max(Math.round(56 * Theme.pt), col.implicitHeight + 16)
    radius: Theme.radius
    color: selected ? Theme.selectedInactive : hover.hovered ? Theme.hover : "transparent"
    border.width: selected ? 1 : 0
    border.color: Qt.rgba(0.88, 0.14, 0.25, 0.5)
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    // A click picks the episode (its streams show beside); double-click plays what's on the drive.
    TapHandler { onTapped: r.picked(r.ep); onDoubleTapped: if (r.playable) r.play(r.ep) }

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
            visible: r.frac > 0
            width: Math.min(parent.width, 220)
            height: 3
            radius: 1.5
            color: Theme.field
            Rectangle { width: parent.width * r.frac; height: parent.height; radius: 1.5; color: Theme.blue }
        }
    }
    AppMenu {
        id: manageMenu
        flat: true
        accent: Theme.accent
        dark: Theme.dark
        popupType: Popup.Item
        model: [{ title: "Episode", items: [
            { id: "search", text: r.playable ? "Search for a Better Copy" : "Search Now", icon: "edit-find|system-search", enabled: true },
            { separator: true, inWindow: r.playable },
            { id: "replace", text: "Delete and Download Another…", icon: "view-refresh|edit-redo", enabled: r.playable, inWindow: r.playable },
            { id: "delete", text: "Delete File…", icon: "edit-delete|user-trash", enabled: r.playable, inWindow: r.playable }
        ] }]
        onTriggered: id => r.manage(r.ep, id)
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
        GButton {
            visible: r.canMark && !r.ep.played && hover.hovered && !(r.ep.season === 0)
            text: "Up to here"
            tip: "Mark this episode and every one before it watched (catching up)"
            onClicked: r.mark(r.ep, true, true)
        }
        GButton {
            visible: r.canMark
            text: r.ep.played ? "✓" : "○"
            tip: r.ep.played ? "Watched: click to mark it not watched" : "Mark watched"
            onClicked: r.mark(r.ep, !r.ep.played, false)
        }
        GButton {
            visible: r.playable && hover.hovered && r.frac > 0
            iconName: "media-skip-backward"
            tip: "Play from the start"
            onClicked: r.playFromStart(r.ep)
        }
        GButton {
            visible: r.playable
            iconName: "media-playback-start"
            tip: r.frac > 0 ? "Resume" : "Play"
            onClicked: r.play(r.ep)
        }
        GButton {
            id: moreButton
            visible: r.canManage && (hover.hovered || manageMenu.visible)
            iconName: "view-more-horizontal|application-menu"
            tip: "Search, replace or delete this episode's file"
            onClicked: manageMenu.openBelow(moreButton)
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
