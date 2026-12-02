import QtQuick
import QtQuick.Controls.Basic

// A Home row: its name and a sideways list of posters (scroll with the
// wheel, a trackpad, or the arrows at the ends).
Column {
    id: row
    property var row: ({ title: "", items: [] })
    signal open(var item)
    signal play(var item)
    spacing: 10
    width: parent ? parent.width : 800

    GLabel {
        x: 24
        text: row.row.title
        font.pixelSize: Theme.title
        font.bold: true
    }
    Item {
        width: parent.width
        height: list.height
        ListView {
            id: list
            width: parent.width
            height: contentItem.childrenRect.height + 4
            orientation: ListView.Horizontal
            spacing: 16
            leftMargin: 24
            rightMargin: 24
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: row.row.items
            delegate: PosterCard {
                required property var modelData
                item: modelData
                onOpen: i => row.open(i)
                onPlay: i => row.play(i)
            }
            // Mouse wheels scroll the page; sideways wheels and trackpads this row.
            WheelHandler {
                orientation: Qt.Horizontal
                onWheel: e => list.flick(e.angleDelta.x * 8, 0)
            }
        }
        GButton {
            visible: !list.atXBeginning && rowHover.hovered
            anchors.left: parent.left
            anchors.leftMargin: 4
            y: Math.round(row.width > 0 ? list.height * 0.4 : 0) - height / 2
            width: 32; height: 48
            flat: false
            iconName: "go-previous"
            tip: "Scroll back"
            onClicked: list.contentX = Math.max(list.originX - list.leftMargin, list.contentX - list.width * 0.8)
        }
        GButton {
            visible: !list.atXEnd && rowHover.hovered
            anchors.right: parent.right
            anchors.rightMargin: 4
            y: Math.round(list.height * 0.4) - height / 2
            width: 32; height: 48
            flat: false
            iconName: "go-next"
            tip: "Scroll on"
            onClicked: list.contentX = Math.min(list.contentWidth - list.width + list.originX + list.rightMargin, list.contentX + list.width * 0.8)
        }
        HoverHandler { id: rowHover }
    }
}
