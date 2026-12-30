import QtQuick

// Momentum scrolling for any Flickable/ListView/GridView: attach directly inside
// the scrollable with `flickable` set. Because this is a WheelHandler (PointerHandler,
// not a visual child Item), it stays pinned to the Flickable's viewport and never
// scrolls off-screen as contentY/contentX advances.
// A horizontal one (a row of posters) only takes sideways gestures and lets
// up-and-down scrolling through to the page.
WheelHandler {
    id: kw
    property Flickable flickable
    property bool horizontal: false
    property real notch: 60
    orientation: horizontal ? Qt.Horizontal : Qt.Vertical
    acceptedDevices: PointerDevice.AllDevices
    acceptedModifiers: Qt.NoModifier
    Kinetic { id: k; target: kw.flickable; horizontal: kw.horizontal; notch: kw.notch }
    onWheel: (e) => {
        if (kw.horizontal) {
            const x = Math.abs(e.angleDelta.x) + Math.abs(e.pixelDelta.x)
            const y = Math.abs(e.angleDelta.y) + Math.abs(e.pixelDelta.y)
            if (y >= x && (x + y) > 0) { e.accepted = false; return }
        }
        k.wheel(e)
    }
    function stop() { k.stop() }
    onFlickableChanged: if (flickable) flickable.interactive = false
}
