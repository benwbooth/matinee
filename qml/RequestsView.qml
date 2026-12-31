import QtQuick
import QtQuick.Controls.Basic

// Requests: what family members asked for, waiting ones first. Approvers
// (the owner) can approve (and download) or deny; everyone sees their own.
Item {
    id: rv
    property var list: null
    property string scope: "all"
    readonly property bool approver: App.role === "owner"
    function reload() { Async.get(App.m, "/api/requests?scope=" + (approver ? scope : "mine"), r => rv.list = r || []) }
    onVisibleChanged: if (visible && App.m && App.m.signedIn) reload()
    function decide(q, approve) {
        Async.send(App.m, "POST", "/api/requests/" + q.id + "/" + (approve ? "approve" : "deny"), { follow: true, reason: "" }, () => {
            App.toast((approve ? "Approved " : "Denied ") + q.name + ".")
            reload()
        })
    }
    function statusText(s) { return ({ pending: "Waiting", approved: "Approved", denied: "Denied", available: "Available", failed: "Couldn't get it" })[s] || s }
    function statusColor(s) { return s === "pending" ? Theme.blue : s === "available" ? Theme.good : s === "denied" || s === "failed" ? Theme.danger : Theme.fgSecondary }

    Segmented {
        id: seg
        x: 24; y: 14
        visible: rv.approver
        model: [{ text: "Everyone's", tip: "Every request, waiting ones first" }, { text: "Waiting", tip: "Only the ones waiting for a yes or no" }]
        current: rv.scope === "pending" ? 1 : 0
        onPicked: i => { rv.scope = i === 1 ? "pending" : "all"; rv.reload() }
    }
    ListView {
        id: list
        leftMargin: 24
        rightMargin: 24
        anchors.top: seg.bottom
        anchors.topMargin: 12
        anchors.bottom: parent.bottom
        width: parent.width
        clip: true
        spacing: 8
        bottomMargin: 20
        model: rv.list || []
        delegate: Rectangle {
            required property var modelData
            width: list.width - 48
            height: Math.max(Math.round(96 * Theme.pt), info.implicitHeight + 20)
            radius: 12
            color: Theme.card
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, 0.05)
            Rectangle {
                id: poster
                x: 10
                anchors.verticalCenter: parent.verticalCenter
                width: Math.round(52 * Theme.pt); height: Math.round(width * 1.5); radius: 6
                color: Theme.field
                clip: true
                Image { anchors.fill: parent; source: App.img(modelData.poster, 185); fillMode: Image.PreserveAspectCrop; asynchronous: true }
            }
            Column {
                id: info
                anchors.left: poster.right
                anchors.leftMargin: 14
                anchors.right: actions.left
                anchors.rightMargin: 12
                anchors.verticalCenter: parent.verticalCenter
                spacing: 3
                GLabel { width: parent.width; text: modelData.name + (modelData.year ? " (" + modelData.year + ")" : ""); font.weight: Font.DemiBold }
                GLabel {
                    width: parent.width
                    color: Theme.fgSecondary
                    font.pixelSize: Theme.small
                    text: [modelData.user_name, modelData.kind === "movie" ? "Movie" : "Show",
                           (modelData.seasons || []).length ? "Seasons " + modelData.seasons.join(", ")
                               : (modelData.kind !== "movie" ? (({ all: "All seasons", latest: "Current season", future: "Upcoming episodes" })[modelData.monitor] || "") : ""),
                           Qt.formatDate(new Date(modelData.created_at), "d MMM")].filter(x => x).join("  ·  ")
                }
                GLabel { width: parent.width; visible: modelData.note !== ""; text: "“" + modelData.note + "”"; color: Theme.fgSecondary; font.italic: true; wrapMode: Text.Wrap; elide: Text.ElideNone }
                GLabel { text: rv.statusText(modelData.status) + (modelData.reason ? ": " + modelData.reason : ""); color: rv.statusColor(modelData.status); font.pixelSize: Theme.small; font.bold: true }
            }
            Row {
                id: actions
                anchors.right: parent.right
                anchors.rightMargin: 12
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                PushButton { visible: rv.approver && modelData.status === "pending"; primary: true; text: "Approve"; tip: modelData.for_kid ? "Let them watch it (and download it)" : "Download it"; onClicked: rv.decide(modelData, true) }
                PushButton { visible: rv.approver && modelData.status === "pending"; text: "Deny"; onClicked: rv.decide(modelData, false) }
            }
        }
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
        KineticWheel { flickable: list; notch: 100 }
    }
    GLabel { anchors.centerIn: list; visible: rv.list !== null && rv.list.length === 0; text: rv.scope === "pending" ? "Nothing waiting." : "No requests yet."; color: Theme.fgSecondary; font.pixelSize: Theme.title }
    BusyDots { anchors.centerIn: parent; running: rv.list === null }
}
