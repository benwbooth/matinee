import QtQuick
import QtQuick.Controls.Basic

// History: what you watched, newest first, grouped by day. Remove one entry
// or clear it all (grown-ups); either also takes unfinished things off
// Continue Watching. Watched marks stay. Incognito plays never show here.
Item {
    id: hv
    property var list: null
    signal openTitle(int id)
    readonly property var me: App.m ? JSON.parse(App.m.meJson || "{}") : ({})
    readonly property bool mayClear: App.role === "owner" || App.role === "adult"
    function reload() { Async.get(App.m, "/api/me/history", r => hv.list = r || [], e => { hv.list = []; Async.onError(e) }) }
    onVisibleChanged: if (visible && App.m && App.m.signedIn) reload()

    function dayOf(iso) {
        const d = new Date(iso), now = new Date()
        const start = x => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime()
        const days = Math.round((start(now) - start(d)) / 86400000)
        if (days === 0) return "Today"
        if (days === 1) return "Yesterday"
        if (days < 7) return Qt.formatDate(d, "dddd")
        return Qt.formatDate(d, d.getFullYear() === now.getFullYear() ? "dddd, MMMM d" : "MMMM d, yyyy")
    }
    function forget(p) {
        Async.send(App.m, "DELETE", "/api/me/history/" + p.id, null, () => { hv.list = hv.list.filter(x => x.id !== p.id); App.toast("Removed " + p.title + " from your history.") })
    }
    function clearAll() {
        Async.send(App.m, "DELETE", "/api/me/history", null, () => { hv.list = []; App.toast("History cleared.") })
    }

    Row {
        id: bar
        x: 24; y: 14
        spacing: 12
        GLabel { text: "History"; font.pixelSize: Theme.title; font.bold: true; anchors.verticalCenter: parent.verticalCenter }
        GLabel {
            anchors.verticalCenter: parent.verticalCenter
            text: hv.me.private === true ? "Incognito is on: nothing you watch now is added." : "What you watched, newest first."
            color: hv.me.private === true ? "#ffb3bd" : Theme.fgSecondary
            font.pixelSize: Theme.small
        }
    }
    PushButton {
        anchors.right: parent.right
        anchors.rightMargin: 24
        y: 12
        visible: hv.mayClear && hv.list !== null && hv.list.length > 0
        destructive: true
        text: "Clear History…"
        tip: "Remove everything here and empty Continue Watching (watched marks stay)"
        onClicked: confirm.open()
    }

    ListView {
        id: view
        anchors.top: bar.bottom
        anchors.topMargin: 14
        anchors.bottom: parent.bottom
        width: parent.width
        leftMargin: 24
        rightMargin: 24
        bottomMargin: 24
        clip: true
        spacing: 2
        model: (hv.list || []).map(p => Object.assign({ day: hv.dayOf(p.last_seen) }, p))
        section.property: "day"
        section.criteria: ViewSection.FullString
        section.delegate: GLabel {
            required property string section
            text: section
            topPadding: 14
            bottomPadding: 6
            color: Theme.fgSecondary
            font.bold: true
            font.pixelSize: Theme.small
        }
        delegate: AbstractButton {
            id: row
            required property var modelData
            width: view.width - 48
            height: Math.round(76 * Theme.pt)
            hoverEnabled: true
            readonly property var p: modelData
            background: Rectangle { radius: 10; color: row.hovered ? Theme.hover : "transparent" }
            onClicked: if (p.title_id) hv.openTitle(p.title_id)
            Row {
                anchors.verticalCenter: parent.verticalCenter
                x: 8
                spacing: 14
                Rectangle {
                    width: Math.round(44 * Theme.pt); height: Math.round(64 * Theme.pt)
                    radius: 6
                    color: Theme.card
                    clip: true
                    Image { anchors.fill: parent; source: App.img(row.p.poster, 120); fillMode: Image.PreserveAspectCrop; asynchronous: true }
                }
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    width: row.width - Math.round(44 * Theme.pt) - 90
                    spacing: 3
                    GLabel { width: parent.width; text: row.p.title || "Something no longer in the library"; font.weight: Font.DemiBold }
                    GLabel { visible: !!row.p.episode; width: parent.width; text: row.p.episode || ""; color: Theme.fgSecondary }
                    GLabel {
                        width: parent.width
                        text: [Qt.formatTime(new Date(row.p.last_seen), "h:mm AP"), row.p.device, row.p.position > 0 ? "up to " + App.clock(row.p.position) : ""].filter(x => x).join("  ·  ")
                        color: Theme.fgTertiary
                        font.pixelSize: Theme.caption
                    }
                }
            }
            GButton {
                anchors.right: parent.right
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                visible: hv.mayClear && (row.hovered || hovered)
                iconName: "edit-delete|user-trash"
                tip: "Remove from your history (and Continue Watching)"
                onClicked: hv.forget(row.p)
            }
        }
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
        KineticWheel { flickable: view; notch: 120 }
    }

    GLabel {
        anchors.centerIn: parent
        visible: hv.list !== null && hv.list.length === 0
        text: "Nothing in your history."
        color: Theme.fgSecondary
        font.pixelSize: Theme.title
    }
    BusyDots { anchors.centerIn: parent; running: hv.list === null }

    Sheet {
        id: confirm
        title: "Clear your history?"
        message: "Everything here goes, and Continue Watching is emptied. What you've marked as watched stays. This can't be undone."
        buttons: [
            PushButton { text: "Cancel"; onClicked: confirm.close() },
            PushButton { destructive: true; text: "Clear History"; onClicked: { hv.clearAll(); confirm.close() } }
        ]
    }
}
