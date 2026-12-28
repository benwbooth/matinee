import QtQuick
import QtQuick.Controls.Basic

// A title in a row or grid: the poster (2:3), how far this person got,
// and its name and year (or the episode for Continue Watching).
// Click opens the title; the round Play button on hover plays it.
Item {
    id: card
    property var item: ({})
    property real posterWidth: Math.round(132 * Theme.pt)
    signal open(var item)
    signal play(var item)
    width: posterWidth
    height: poster.height + 8 + name.height + (sub.visible ? sub.height : 0)

    readonly property bool hovered: hover.hovered
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: card.open(card.item) }

    Rectangle {
        id: poster
        width: parent.width
        height: Math.round(width * 1.5)
        radius: Theme.radius + 2
        color: Theme.card
        clip: true
        border.width: card.hovered ? 2 : 1
        border.color: card.hovered ? Theme.accent : Qt.rgba(1, 1, 1, 0.07)
        scale: card.hovered ? 1.03 : 1
        Behavior on scale { enabled: !Theme.reduceMotion; NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
        layer.enabled: true
        Image {
            id: img
            anchors.fill: parent
            source: card.item.poster ? App.img(card.item.poster, 300) : ""
            sourceSize.width: 300
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            opacity: status === Image.Ready ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 160 } }
        }
        GLabel {
            visible: img.status !== Image.Ready
            anchors.fill: parent
            anchors.margins: 10
            text: card.item.title || ""
            wrapMode: Text.Wrap
            elide: Text.ElideNone
            horizontalAlignment: Text.AlignHCenter
            color: Theme.fgSecondary
            font.pixelSize: Theme.small
        }
        // Watched: a tick; part watched: a bar along the bottom.
        Rectangle {
            visible: (card.item.watched || 0) >= 0.999
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 6
            width: 22; height: 22; radius: 11
            color: Theme.accent
            GLabel { anchors.centerIn: parent; text: "✓"; color: "white"; font.pixelSize: Theme.small; font.bold: true }
        }
        Rectangle {
            readonly property real frac: card.item.position && card.item.runtime ? card.item.position / card.item.runtime : (card.item.watched || 0)
            visible: frac > 0.005 && frac < 0.999
            anchors.bottom: parent.bottom
            width: parent.width
            height: 4
            color: Qt.rgba(0, 0, 0, 0.5)
            Rectangle { width: parent.width * parent.frac; height: parent.height; color: Theme.blue }
        }
        // Kids: not allowed yet.
        Rectangle {
            visible: card.item.locked === true
            anchors.fill: parent
            color: Qt.rgba(0, 0, 0, 0.45)
            GLabel { anchors.centerIn: parent; text: "🔒"; font.pixelSize: 28 }
        }
        GButton {
            readonly property bool showPlay: card.hovered && card.item.playable === true && card.item.locked !== true
            opacity: showPlay ? 1 : 0
            visible: opacity > 0.01
            Behavior on opacity { enabled: !Theme.reduceMotion; NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
            anchors.centerIn: parent
            width: 48; height: 48
            capsule: true
            flat: false
            iconName: "media-playback-start"
            iconSize: 22
            tint: "white"
            tip: card.item.subtitle ? "Play " + card.item.subtitle : "Play"
            background: Rectangle { radius: 24; color: parent.down ? Theme.accent : Qt.rgba(Theme.accent.r, Theme.accent.g, Theme.accent.b, 0.88); border.width: 2; border.color: Qt.rgba(1, 1, 1, 0.25) }
            onClicked: card.play(card.item)
        }
    }
    GLabel {
        id: name
        anchors.top: poster.bottom
        anchors.topMargin: 8
        width: parent.width
        text: card.item.title || ""
        font.pixelSize: Theme.small
        font.weight: Font.Medium
    }
    GLabel {
        id: sub
        anchors.top: name.bottom
        width: parent.width
        visible: text !== ""
        text: card.item.subtitle || (card.item.year ? String(card.item.year) : "")
        font.pixelSize: Theme.caption
        color: Theme.fgSecondary
    }
    GTip { visible: card.hovered && !card.item.poster; text: card.item.title || "" }
}
