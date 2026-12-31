import QtQuick
import QtQuick.Controls.Basic

// A Discover title, as Seerr draws them: the poster with its kind (blue
// MOVIE / purple SERIES), status and ON VIDEO (out on digital or disc), and
// on hover the year (and since when it's on video), name, what it's about
// and what you can do: Add (owner) or Request, Stream, watchlist.
// Clicking anywhere else opens its page.
Item {
    id: dc
    property var item: ({})
    property real posterWidth: Math.round(150 * Theme.pt)
    signal open(var item)
    signal add(var item)
    signal stream(var item)
    signal watchlist(var item)
    width: posterWidth
    height: Math.round(posterWidth * 1.5)

    readonly property bool hovered: hover.hovered
    property bool hoverSettled: false
    onHoveredChanged: if (!hovered) hoverSettled = false
    Timer {
        id: hoverTimer
        interval: 90
        running: dc.hovered && !dc.hoverSettled
        onTriggered: dc.hoverSettled = true
    }
    readonly property bool owner: App.role === "owner"
    readonly property bool kid: App.role === "kid" || App.role === "guest"
    readonly property string status: item.status || ""
    readonly property bool canAdd: (status === "" || status === "none") && !kid
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: dc.open(dc.item) }

    Rectangle {
        id: frame
        anchors.fill: parent
        radius: 10
        color: Theme.card
        clip: true
        scale: dc.hovered ? 1.04 : 1
        z: dc.hovered ? 2 : 0
        Behavior on scale { enabled: !Theme.reduceMotion; NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
        border.width: dc.hovered ? 2 : 1
        border.color: dc.hovered ? Qt.rgba(1, 1, 1, 0.3) : Qt.rgba(1, 1, 1, 0.07)
        Image {
            id: img
            anchors.fill: parent
            anchors.margins: 1
            source: App.img(dc.item.poster, 300)
            sourceSize.width: 300
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            opacity: status === Image.Ready ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 160 } }
        }
        GLabel {
            visible: img.status !== Image.Ready && !dc.hoverSettled
            anchors.fill: parent
            anchors.margins: 12
            text: dc.item.name || ""
            wrapMode: Text.Wrap
            elide: Text.ElideNone
            horizontalAlignment: Text.AlignHCenter
            color: Theme.fgSecondary
        }
        // Kind and status.
        Rectangle {
            x: 8; y: 8
            height: 18
            width: kindText.implicitWidth + 14
            radius: 9
            color: dc.item.kind === "movie" ? Qt.rgba(0.15, 0.39, 0.92, 0.95) : Qt.rgba(0.49, 0.23, 0.93, 0.95)
            GLabel { id: kindText; anchors.centerIn: parent; text: dc.item.kind === "movie" ? "MOVIE" : "SERIES"; color: "white"; font.pixelSize: 9.5 * Theme.pt; font.weight: Font.Black; font.letterSpacing: 0.8 }
        }
        Rectangle {
            visible: dc.status !== "" && dc.status !== "none"
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 7
            width: 22; height: 22; radius: 11
            color: dc.status === "available" || dc.status === "partial" ? Theme.good : dc.status === "blocked" ? Theme.danger : Theme.blue
            GLabel {
                anchors.centerIn: parent
                text: dc.status === "available" || dc.status === "partial" ? "✓" : dc.status === "blocked" ? "⊘" : "●"
                color: "white"; font.pixelSize: Theme.caption; font.bold: true
            }
            GTip { visible: statusHover.hovered; text: ({ available: "In the library", partial: "Partly in the library", pending: "Asked for", requested: "On its way", blocked: "Blocked" })[dc.status] || "" }
            HoverHandler { id: statusHover }
        }
        Rectangle {
            visible: !!dc.item.rating && !dc.hoverSettled
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.margins: 8
            height: 18
            width: ratingText.implicitWidth + 12
            radius: 9
            color: Qt.rgba(0, 0, 0, 0.7)
            GLabel { id: ratingText; anchors.centerIn: parent; text: dc.item.rating ? "★ " + Number(dc.item.rating).toFixed(1) : ""; color: "#ffd27a"; font.pixelSize: Theme.caption; font.bold: true }
        }
        // Out on digital or disc.
        Rectangle {
            visible: !!dc.item.on_video && !dc.hoverSettled
            anchors.left: parent.left
            anchors.bottom: parent.bottom
            anchors.margins: 8
            height: 18
            width: videoText.implicitWidth + 14
            radius: 9
            color: Qt.rgba(0.05, 0.58, 0.53, 0.95)
            GLabel { id: videoText; anchors.centerIn: parent; text: "ON VIDEO"; color: "white"; font.pixelSize: 9.5 * Theme.pt; font.weight: Font.Black; font.letterSpacing: 0.8 }
        }
        // Details and actions on hover (lazily instantiated & debounced so Discover scrolling stays buttery smooth).
        Loader {
            anchors.fill: parent
            active: dc.hoverSettled
            sourceComponent: Component {
                Rectangle {
                    anchors.fill: parent
                    gradient: Gradient {
                        GradientStop { position: 0.0; color: Qt.rgba(0.04, 0.04, 0.06, 0.35) }
                        GradientStop { position: 0.45; color: Qt.rgba(0.04, 0.04, 0.06, 0.85) }
                        GradientStop { position: 1.0; color: Qt.rgba(0.04, 0.04, 0.06, 0.97) }
                    }
                    Column {
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        anchors.margins: 10
                        spacing: 4
                        GLabel {
                            width: parent.width
                            text: [dc.item.year ? String(dc.item.year) : "", dc.item.on_video ? (dc.item.video_date ? "on video since " + dc.item.video_date : "on video") : ""].filter(t => t).join(" · ")
                            color: Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true; wrapMode: Text.Wrap; visible: text !== ""
                        }
                        GLabel { width: parent.width; text: dc.item.name || ""; font.bold: true; wrapMode: Text.Wrap; elide: Text.ElideRight; maximumLineCount: 2 }
                        GLabel {
                            width: parent.width
                            text: dc.item.overview || ""
                            color: Qt.rgba(1, 1, 1, 0.78)
                            font.pixelSize: Theme.caption
                            wrapMode: Text.Wrap
                            elide: Text.ElideRight
                            maximumLineCount: 4
                            visible: text !== ""
                        }
                        Flow {
                            width: parent.width
                            spacing: 5
                            topPadding: 4
                            CardButton { visible: dc.canAdd; primary: true; text: dc.owner ? "＋ Add" : "Request"; tip: dc.item.kind === "series" ? "Choose which episodes to watch and download" : (dc.owner ? "Add it: Matinee watches for it and downloads it" : "Ask for it to be added"); onClicked: dc.add(dc.item) }
                            CardButton { visible: !dc.kid; text: "▶ Stream"; tip: "Stream it now: nothing is saved on the drive"; onClicked: dc.stream(dc.item) }
                            CardButton { visible: dc.kid; primary: true; text: "Ask"; tip: "A grown-up gets a message and can say yes"; onClicked: dc.open(dc.item) }
                            CardButton { text: dc.item.on_watchlist ? "✓" : "☆"; tip: dc.item.on_watchlist ? "On your watchlist" : "Add to your watchlist"; onClicked: dc.watchlist(dc.item) }
                        }
                    }
                }
            }
        }
    }

    component CardButton: AbstractButton {
        id: cb
        property bool primary: false
        property string tip: ""
        implicitHeight: Math.round(24 * Theme.pt)
        implicitWidth: lbl.implicitWidth + 16
        hoverEnabled: true
        background: Rectangle {
            radius: 7
            color: cb.primary ? (cb.hovered ? Theme.accentBright : Theme.accent) : (cb.hovered ? Qt.rgba(1, 1, 1, 0.24) : Qt.rgba(1, 1, 1, 0.13))
            border.width: 1
            border.color: cb.primary ? Theme.accent : Qt.rgba(1, 1, 1, 0.16)
        }
        contentItem: GLabel { id: lbl; text: cb.text; color: "white"; font.pixelSize: Theme.small; font.bold: true; horizontalAlignment: Text.AlignHCenter }
        GTip { visible: cb.hovered && cb.tip !== ""; text: cb.tip }
    }
}
