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
    GSwitch {
        width: parent.width
        text: "Auto Crop everything"
        tip: "Trim the black bars of every video, not only the titles you turned it on for"
        checked: ss.s.auto_crop === true
        onToggled: ss.put("auto_crop", checked)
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
