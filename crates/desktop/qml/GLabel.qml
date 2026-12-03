import QtQuick

// All text in Matinee: native rendering, the system face at 13 pt.
// Text cut off with "…" shows all of it in a tooltip on hover (prefer
// wrapMode + maximumLineCount where there's room, so less gets cut).
Text {
    id: lbl
    color: Theme.fg
    font.family: Theme.family
    font.pixelSize: Theme.body
    renderType: Text.NativeRendering
    elide: Text.ElideRight
    verticalAlignment: Text.AlignVCenter
    textFormat: Text.PlainText
    // Opt out where the item around the label already has its own tooltip.
    property bool tipWhenCut: true
    HoverHandler { id: cutHover; enabled: lbl.tipWhenCut && lbl.truncated }
    // By URL, not inline: GTip itself draws with a GLabel.
    Loader {
        active: cutHover.enabled && cutHover.hovered
        source: "GTip.qml"
        onLoaded: { item.parent = lbl; item.text = lbl.text; item.visible = true }
    }
}
