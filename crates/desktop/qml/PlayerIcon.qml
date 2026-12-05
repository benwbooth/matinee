import QtQuick
import QtQuick.Shapes

// The player's own icons: drawn strokes on a 24-unit grid, so they're crisp
// at any size and match each other (the icon theme's media glyphs don't).
Item {
    id: pi
    property string kind: ""
    property color color: "white"
    property real size: 22
    width: size; height: size

    readonly property var strokes: ({
        subtitles: "M6 5h12a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3z M7 15h3 M12 15h5 M7 11.5h6 M15 11.5h2",
        audio: "M9 18V5.5l11-2v12.5 M6 15.5a2.75 2.75 0 1 0 0 5.5a2.75 2.75 0 1 0 0-5.5z M17.25 13.5a2.75 2.75 0 1 0 0 5.5a2.75 2.75 0 1 0 0-5.5z",
        crop: "M6 2.5v13.5a2 2 0 0 0 2 2h13.5 M18 21.5V8a2 2 0 0 0-2-2H2.5",
        fullscreen: "M8.5 3.5h-3a2 2 0 0 0-2 2v3 M20.5 8.5v-3a2 2 0 0 0-2-2h-3 M3.5 15.5v3a2 2 0 0 0 2 2h3 M15.5 20.5h3a2 2 0 0 0 2-2v-3",
        restore: "M8.5 3.5v3a2 2 0 0 1-2 2h-3 M20.5 8.5h-3a2 2 0 0 1-2-2v-3 M3.5 15.5h3a2 2 0 0 1 2 2v3 M15.5 20.5v-3a2 2 0 0 1 2-2h3",
        back: "M4 12a8 8 0 1 0 2.4-5.7 M4 3.5v4.5h4.5",
        forward: "M20 12a8 8 0 1 1-2.4-5.7 M20 3.5v4.5h-4.5",
        next: "M19 5v14",
        volume: "M15.5 9a4 4 0 0 1 0 6 M18.5 6a8 8 0 0 1 0 12",
        muted: "M16 9.5l5 5 M21 9.5l-5 5",
        close: "M6 6l12 12 M18 6L6 18",
        info: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z M12 11v5.5",
        motion: "M10.5 6h8.5a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8.5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z M5.5 8.5v7 M3 10.5v3"
    })
    readonly property var fills: ({
        play: "M7.5 4.8v14.4a1 1 0 0 0 1.53.85l11.2-7.2a1 1 0 0 0 0-1.7L9.03 3.95A1 1 0 0 0 7.5 4.8z",
        pause: "M6.5 4.5h3.5a.5.5 0 0 1 .5.5v14a.5.5 0 0 1-.5.5H6.5a.5.5 0 0 1-.5-.5V5a.5.5 0 0 1 .5-.5z M14 4.5h3.5a.5.5 0 0 1 .5.5v14a.5.5 0 0 1-.5.5H14a.5.5 0 0 1-.5-.5V5a.5.5 0 0 1 .5-.5z",
        next: "M5 5.2v13.6a.8.8 0 0 0 1.25.66l9.5-6.8a.8.8 0 0 0 0-1.32l-9.5-6.8A.8.8 0 0 0 5 5.2z",
        volume: "M11 5.2v13.6a.6.6 0 0 1-1 .45L6 15.5H3.5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1H6l4-3.75a.6.6 0 0 1 1 .45z",
        muted: "M11 5.2v13.6a.6.6 0 0 1-1 .45L6 15.5H3.5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1H6l4-3.75a.6.6 0 0 1 1 .45z",
        info: "M12 6.6a1.25 1.25 0 1 0 0 2.5a1.25 1.25 0 1 0 0-2.5z"
    })

    Shape {
        width: 24; height: 24
        scale: pi.size / 24
        transformOrigin: Item.TopLeft
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            fillColor: pi.color
            strokeColor: "transparent"
            PathSvg { path: pi.fills[pi.kind] || "" }
        }
        ShapePath {
            fillColor: "transparent"
            strokeColor: pi.color
            strokeWidth: 1.9
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: pi.strokes[pi.kind] || "" }
        }
    }
    // "10" inside the skip-back / skip-forward circles.
    Text {
        visible: pi.kind === "back" || pi.kind === "forward"
        anchors.centerIn: parent
        anchors.verticalCenterOffset: pi.size * 0.03
        text: "10"
        color: pi.color
        font.family: Theme.family
        font.pixelSize: Math.round(pi.size * 0.36)
        font.bold: true
        renderType: Text.NativeRendering
    }
}
