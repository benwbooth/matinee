import QtQuick
import QtQuick.Controls.Basic

// A round player control: one of PlayerIcon's icons, a soft hover disc, a
// help tag. `on` tints it the accent (Auto Crop on, subtitles showing).
AbstractButton {
    id: b
    property string kind: ""
    property string tip: ""
    property bool on: false
    property bool big: false
    width: Math.round((big ? 48 : 40) * Theme.pt)
    height: width
    hoverEnabled: true
    focusPolicy: Qt.NoFocus
    background: Rectangle {
        radius: width / 2
        color: b.down ? Qt.rgba(1, 1, 1, 0.22) : b.hovered ? Qt.rgba(1, 1, 1, 0.12) : "transparent"
        Behavior on color { ColorAnimation { duration: 90 } }
    }
    contentItem: Item {
        PlayerIcon {
            anchors.centerIn: parent
            kind: b.kind
            size: Math.round((b.big ? 26 : 21) * Theme.pt)
            color: b.on ? Theme.accentBright : "white"
            scale: b.down ? 0.92 : 1
            Behavior on scale { NumberAnimation { duration: 80 } }
        }
    }
    GTip { visible: b.hovered && b.tip !== ""; text: b.tip }
}
