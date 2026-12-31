import QtQuick
import QtQuick.Controls.Basic

// Page arrows for a sideways list (a row of posters): a round › on the right
// that's always there while there's more, ‹ on the left once you've moved.
// Each click glides one screenful.
Item {
    id: ra
    property Flickable flickable
    property real buttonSize: Math.round(40 * Theme.pt)
    anchors.fill: flickable
    z: 5
    readonly property real minX: flickable ? flickable.originX : 0
    readonly property real maxX: flickable ? flickable.originX + Math.max(0, (flickable.leftMargin || 0) + flickable.contentWidth + (flickable.rightMargin || 0) - flickable.width) : 0
    readonly property bool more: flickable && flickable.contentWidth > 0 && maxX > minX + 2 && flickable.contentX < maxX - 2
    readonly property bool back: flickable && flickable.contentX > minX + 2
    function page(dir) {
        if (!flickable) return
        glide.stop()
        glide.from = flickable.contentX
        glide.to = Math.max(minX, Math.min(maxX, flickable.contentX + dir * flickable.width * 0.85))
        glide.start()
    }
    NumberAnimation { id: glide; target: ra.flickable; property: "contentX"; duration: Theme.reduceMotion ? 0 : 420; easing.type: Easing.OutCubic }
    component Arrow: AbstractButton {
        id: a
        property string glyph: "›"
        width: ra.buttonSize; height: ra.buttonSize
        anchors.verticalCenter: parent.verticalCenter
        hoverEnabled: true
        opacity: visible ? 1 : 0
        background: Rectangle {
            radius: width / 2
            color: a.down ? Theme.accent : a.hovered ? Qt.rgba(0.75, 0.09, 0.18, 0.92) : Qt.rgba(0.06, 0.06, 0.09, 0.86)
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, a.hovered ? 0.35 : 0.18)
        }
        contentItem: GLabel { text: a.glyph; color: "white"; font.pixelSize: Math.round(ra.buttonSize * 0.62); font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; topPadding: -3 }
    }
    Arrow { anchors.right: parent.right; anchors.rightMargin: 8; visible: ra.more; glyph: "›"; onClicked: ra.page(1); GTip { visible: parent.hovered; text: "More" } }
    Arrow { anchors.left: parent.left; anchors.leftMargin: 8; visible: ra.back; glyph: "‹"; onClicked: ra.page(-1); GTip { visible: parent.hovered; text: "Back" } }
}
