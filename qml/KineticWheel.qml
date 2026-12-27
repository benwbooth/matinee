import QtQuick

// Momentum scrolling for any Flickable/ListView/GridView (grove's and Kog's
// glide): put one inside the scrollable's parent with `flickable` set. It
// takes the wheel from the list (whose own wheel scrolling is turned off).
// A horizontal one (a row of posters) only takes sideways gestures and lets
// up-and-down scrolling through to the page.
Item {
    id: kw
    property Flickable flickable
    property bool horizontal: false
    property real notch: 60
    anchors.fill: parent
    z: -1
    Kinetic { id: k; target: kw.flickable; horizontal: kw.horizontal; notch: kw.notch }
    WheelHandler {
        acceptedDevices: PointerDevice.AllDevices
        acceptedModifiers: Qt.NoModifier
        orientation: kw.horizontal ? Qt.Horizontal : Qt.Vertical
        onWheel: (e) => {
            if (kw.horizontal) {
                const x = Math.abs(e.angleDelta.x) + Math.abs(e.pixelDelta.x)
                const y = Math.abs(e.angleDelta.y) + Math.abs(e.pixelDelta.y)
                if (y >= x && (x + y) > 0) { e.accepted = false; return }
            }
            k.wheel(e)
        }
    }
    function stop() { k.stop() }
    onFlickableChanged: if (flickable) flickable.interactive = false
}
