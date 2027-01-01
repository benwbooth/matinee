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
    property bool isUpNext: false
    readonly property bool playable: !!ep.file && ep.file.present !== false
    readonly property bool watched: !!ep.played
    readonly property real frac: ep.runtime > 0 && ep.position > 0 ? Math.min(1, ep.position / (ep.runtime * 60)) : 0
    height: Math.max(Math.round(56 * Theme.pt), col.implicitHeight + 16)
    radius: Theme.radius
    color: selected ? Theme.selectedInactive
         : hover.hovered ? Theme.hover
         : isUpNext ? Qt.rgba(Theme.accent.r, Theme.accent.g, Theme.accent.b, 0.10)
         : "transparent"
    border.width: selected ? 1 : isUpNext ? 1 : 0
    border.color: selected ? Qt.rgba(0.88, 0.14, 0.25, 0.5) : Qt.rgba(Theme.accent.r, Theme.accent.g, Theme.accent.b, 0.35)
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    // A click picks the episode (its streams show beside); double-click plays what's on the drive;
    // right-click opens the episode menu (including "Mark Watched Up to Here").
    TapHandler { onTapped: r.picked(r.ep); onDoubleTapped: if (r.playable) r.play(r.ep) }
    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: (point) => manageMenu.openAt(r, point.position.x, point.position.y)
    }

    // Left accent stripe for the Up Next episode.
    Rectangle {
        visible: r.isUpNext
        x: 0; y: 6
        width: 3
        height: parent.height - 12
        radius: 1.5
        color: Theme.accent
    }

    GLabel {
        id: num
        x: 10
        width: Math.round(34 * Theme.pt)
        anchors.verticalCenter: parent.verticalCenter
        text: r.ep.number
        horizontalAlignment: Text.AlignRight
        color: r.isUpNext ? Theme.accentBright : r.watched ? Theme.fgTertiary : Theme.fgSecondary
        font.pixelSize: Theme.title
        font.bold: r.isUpNext
    }
    Column {
        id: col
        anchors.left: num.right
        anchors.leftMargin: 16
        anchors.right: side.left
        anchors.rightMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        spacing: 3
        Row {
            width: parent.width
            spacing: 8
            GLabel {
                id: titleLabel
                width: Math.min(implicitWidth, parent.width - (upNextPill.visible ? upNextPill.width + 8 : 0) - (watchedPill.visible ? watchedPill.width + 8 : 0))
                text: r.ep.name || ("Episode " + r.ep.number)
                font.weight: r.isUpNext ? Font.DemiBold : Font.Medium
                color: r.watched ? Theme.fgTertiary : (r.isUpNext || r.playable ? Theme.fg : Theme.fgSecondary)
                anchors.verticalCenter: parent.verticalCenter
            }
            Rectangle {
                id: upNextPill
                visible: r.isUpNext
                anchors.verticalCenter: parent.verticalCenter
                height: Math.round(18 * Theme.pt)
                width: upNextText.implicitWidth + 12
                radius: height / 2
                color: Theme.accent
                GLabel {
                    id: upNextText
                    anchors.centerIn: parent
                    text: "UP NEXT"
                    color: "white"
                    font.pixelSize: Math.round(9.5 * Theme.pt)
                    font.weight: Font.Black
                    font.letterSpacing: 0.7
                }
            }
            Rectangle {
                id: watchedPill
                visible: r.watched && !r.isUpNext
                anchors.verticalCenter: parent.verticalCenter
                height: Math.round(18 * Theme.pt)
                width: watchedText.implicitWidth + 12
                radius: height / 2
                color: Qt.rgba(0.22, 0.72, 0.36, 0.18)
                GLabel {
                    id: watchedText
                    anchors.centerIn: parent
                    text: "✓ WATCHED"
                    color: Qt.rgba(0.42, 0.88, 0.52, 1)
                    font.pixelSize: Math.round(9 * Theme.pt)
                    font.weight: Font.Bold
                    font.letterSpacing: 0.5
                }
            }
        }
        GLabel {
            width: parent.width
            visible: text !== ""
            text: r.ep.overview || ""
            color: r.watched ? Theme.fgTertiary : Theme.fgSecondary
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
            { id: "markUpTo", text: "Mark Watched Up to Here", icon: "checkmark|emblem-ok-symbolic", enabled: r.canMark && !r.watched && r.ep.season !== 0, inWindow: r.canMark && !r.watched && r.ep.season !== 0 },
            { separator: true, inWindow: r.canMark && !r.watched && r.ep.season !== 0 && r.canManage },
            { id: "search", text: r.playable ? "Search for a Better Copy" : "Search Now", icon: "edit-find|system-search", enabled: r.canManage, inWindow: r.canManage },
            { separator: true, inWindow: r.canManage && r.playable },
            { id: "replace", text: "Delete and Download Another…", icon: "view-refresh|edit-redo", enabled: r.canManage && r.playable, inWindow: r.canManage && r.playable },
            { id: "delete", text: "Delete File…", icon: "edit-delete|user-trash", enabled: r.canManage && r.playable, inWindow: r.canManage && r.playable }
        ] }]
        onTriggered: id => {
            if (id === "markUpTo") r.mark(r.ep, true, true)
            else r.manage(r.ep, id)
        }
    }
    // Fixed-width columns on the right so rows align vertically and nothing
    // ever shifts or reflows on hover.
    Row {
        id: side
        anchors.right: parent.right
        anchors.rightMargin: 10
        anchors.verticalCenter: parent.verticalCenter
        spacing: 10
        Column {
            width: Math.round(136 * Theme.pt)
            anchors.verticalCenter: parent.verticalCenter
            spacing: 4
            GLabel {
                width: parent.width
                horizontalAlignment: Text.AlignRight
                color: r.watched ? Theme.fgTertiary : Theme.fgSecondary
                font.pixelSize: Theme.small
                visible: text !== ""
                text: [r.ep.air_date ? Qt.formatDate(new Date(r.ep.air_date + "T12:00:00"), "d MMM yyyy") : "", App.duration(r.ep.runtime)].filter(x => x).join("  ·  ")
            }
            Rectangle {
                visible: r.playable
                anchors.right: parent.right
                width: downloaded.implicitWidth + 14
                height: Math.round(18 * Theme.pt)
                radius: height / 2
                color: Qt.rgba(0.18, 0.75, 0.44, 0.16)
                GLabel {
                    id: downloaded
                    anchors.centerIn: parent
                    text: "✓ Downloaded"
                    font.pixelSize: Theme.caption
                    font.weight: Font.DemiBold
                    color: "#69df9d"
                }
            }
        }
        GButton {
            visible: r.canMark
            text: r.ep.played ? "✓" : "○"
            tint: r.ep.played ? Qt.rgba(0.42, 0.88, 0.52, 1) : Theme.fgSecondary
            tip: r.ep.played ? "Watched: click to mark it not watched" : "Mark watched (right-click row for 'Up to here')"
            Accessible.name: tip
            onClicked: r.mark(r.ep, !r.ep.played, false)
        }
        Item {
            visible: r.playable || r.canStream || r.canManage
            width: Math.round(146 * Theme.pt)
            height: Math.round(30 * Theme.pt)
            anchors.verticalCenter: parent.verticalCenter
            Row {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6
                GButton {
                    visible: r.playable && r.frac > 0
                    iconName: "media-skip-backward"
                    tip: "Play from the start"
                    Accessible.name: tip
                    onClicked: r.playFromStart(r.ep)
                }
                GButton {
                    visible: r.playable
                    iconName: "media-playback-start"
                    tip: r.frac > 0 ? "Resume" : "Play"
                    Accessible.name: tip
                    onClicked: r.play(r.ep)
                }
                // Missing episodes get a direct Search button (always laid out,
                // never shifting on hover).
                GButton {
                    visible: r.canManage && !r.playable
                    iconName: "edit-find|system-search"
                    tint: Theme.fg
                    tip: "Search indexers and download this episode now"
                    Accessible.name: tip
                    onClicked: r.manage(r.ep, "search")
                }
                GButton {
                    id: moreButton
                    visible: r.canManage && r.playable
                    iconName: "view-more-horizontal|application-menu"
                    tint: Theme.fgSecondary
                    tip: "Search for a better copy, replace or delete this episode's file"
                    Accessible.name: tip
                    onClicked: manageMenu.openBelow(moreButton)
                }
                GButton {
                    visible: r.canStream
                    iconName: "network-wireless|media-playback-start"
                    tint: "#81b1ff"
                    tip: r.playable ? "Other releases: stream or download" : "Stream it from your indexers (nothing is saved on the drive)"
                    Accessible.name: tip
                    onClicked: r.stream(r.ep)
                }
            }
        }
        GLabel {
            visible: !r.playable && !r.canStream && !r.canManage
            anchors.verticalCenter: parent.verticalCenter
            text: "Not on the drive"
            color: Theme.fgTertiary
            font.pixelSize: Theme.small
        }
    }
}
