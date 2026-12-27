import QtQuick
import QtQuick.Controls.Basic

// Settings: each row says what it does.
Sheet {
    id: ss
    title: "Settings"
    readonly property var s: JSON.parse(App.m ? App.m.settingsJson || "{}" : "{}")
    function put(k, v) { const n = Object.assign({}, s); n[k] = v; App.m.saveSettings(JSON.stringify(n)) }

    Row {
        width: parent.width
        spacing: 12
        Column {
            width: parent.width - look.width - 12
            GLabel { text: "Appearance"; font.weight: Font.Medium }
            GLabel { width: parent.width; text: "Automatic follows Hearth's light or dark mode."; color: Theme.fgSecondary; font.pixelSize: Theme.small; wrapMode: Text.Wrap; elide: Text.ElideNone }
        }
        Segmented {
            id: look
            anchors.verticalCenter: parent.verticalCenter
            model: [{ text: "Automatic", tip: "Light or dark as the desktop is" }, { text: "Light", tip: "Always light" }, { text: "Dark", tip: "Always dark" }]
            current: Math.max(0, ["auto", "light", "dark"].indexOf(ss.s.appearance || "auto"))
            onPicked: i => ss.put("appearance", ["auto", "light", "dark"][i])
        }
    }
    Rectangle { width: parent.width; height: 1; color: Theme.separator }
    Row {
        width: parent.width
        spacing: 12
        readonly property bool hasRife: App.m ? (App.m.env("MATINEE_FRAMEGEN_SCRIPT") !== "" && App.m.env("MATINEE_RIFE_DIR") !== "") : false
        readonly property var modes: hasRife ? ["off", "smooth", "framegen"] : ["off", "smooth"]
        Column {
            width: parent.width - motionSeg.width - 12
            GLabel { text: "Motion"; font.weight: Font.Medium }
            GLabel {
                width: parent.width
                text: "Smooth removes 24 fps judder by blending frames on the GPU. Frame gen synthesizes new frames up to 60 fps with RIFE."
                color: Theme.fgSecondary; font.pixelSize: Theme.small; wrapMode: Text.Wrap; elide: Text.ElideNone
            }
        }
        Segmented {
            id: motionSeg
            anchors.verticalCenter: parent.verticalCenter
            model: parent.hasRife
                ? [{ text: "Off", tip: "Original frame rate" }, { text: "Smooth", tip: "GPU frame blending (removes 24 fps judder)" }, { text: "Frame gen", tip: "GPU neural frame generation (RIFE, up to 60 fps)" }]
                : [{ text: "Off", tip: "Original frame rate" }, { text: "Smooth", tip: "GPU frame blending (removes 24 fps judder)" }]
            current: Math.max(0, parent.modes.indexOf(ss.s.motion || "off"))
            onPicked: i => ss.put("motion", parent.modes[i])
        }
    }
    Rectangle { width: parent.width; height: 1; color: Theme.separator }
    Row {
        width: parent.width
        spacing: 12
        Column {
            width: parent.width - out.width - 12
            GLabel { text: "Server"; font.weight: Font.Medium }
            GLabel { width: parent.width; text: App.m ? App.m.server : ""; color: Theme.fgSecondary; font.pixelSize: Theme.small }
        }
        PushButton {
            id: out
            anchors.verticalCenter: parent.verticalCenter
            text: "Sign Out"
            tip: "Sign out on this computer (to sign in as someone else or to another server)"
            onClicked: { ss.close(); App.m.signOut() }
        }
    }
    buttons: [ PushButton { primary: true; text: "Done"; onClicked: ss.close() } ]
}
