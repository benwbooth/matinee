import QtQuick
import QtQuick.Controls.Basic

// The streams list in a sheet, for windows too narrow to show it beside a
// title's details (StreamsPanel does the work: results as they come, slow
// sites apart from failed ones, Search Again).
Sheet {
    id: ss
    signal stream(var req)
    title: "Stream"
    width: Math.min(parent ? parent.width - 60 : 760, Math.round(720 * Theme.pt))
    function openFor(t) { panel.target = t; open() }
    onClosed: panel.target = null
    StreamsPanel {
        id: panel
        width: parent.width
        height: Math.round(460 * Theme.pt)
        onStream: req => { ss.close(); ss.stream(req) }
        onPlayFile: req => { ss.close(); ss.stream(req) }
    }
    buttons: [ PushButton { text: "Close"; onClicked: ss.close() } ]
}
