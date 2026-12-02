import QtQuick
import QtQuick.Controls.Basic

// Sign in to a Matinee server: its address, a user name and password.
// The session is kept in the keyring, so this is needed once per computer.
Sheet {
    id: si
    title: "Sign in to Matinee"
    message: "Use the same user name and password as on the Matinee web page."
    closePolicy: Popup.NoAutoClose
    property bool working: false
    property string error: ""
    onAboutToShow: {
        error = ""
        server.text = App.m.server || "http://localhost:8797"
        password.text = ""
        Qt.callLater(() => (user.text ? password : user).forceActiveFocus())
    }
    function go() {
        if (working || !user.text || !password.text) return
        working = true
        error = ""
        Async.call(App.m, k => App.m.signIn(k, server.text, user.text, password.text), r => {
            working = false
            if (r.ok) si.close()
            else error = r.error || "That didn't work."
        })
    }

    GLabel { text: "Server"; font.pixelSize: Theme.small; color: Theme.fgSecondary }
    GField {
        id: server
        width: parent.width
        placeholderText: "http://server:8797"
        tip: "The address of your Matinee server, as in the browser"
        onAccepted: user.forceActiveFocus()
    }
    GLabel { text: "User name"; font.pixelSize: Theme.small; color: Theme.fgSecondary }
    GField { id: user; width: parent.width; onAccepted: password.forceActiveFocus() }
    GLabel { text: "Password"; font.pixelSize: Theme.small; color: Theme.fgSecondary }
    GField { id: password; width: parent.width; echoMode: TextInput.Password; onAccepted: si.go() }
    GLabel {
        width: parent.width
        visible: si.error !== ""
        text: si.error
        color: Theme.danger
        wrapMode: Text.Wrap
        elide: Text.ElideNone
    }
    buttons: [
        BusyDots { anchors.verticalCenter: parent.verticalCenter; running: si.working },
        PushButton { text: "Quit"; tip: "Close Matinee"; onClicked: Qt.quit() },
        PushButton { primary: true; text: "Sign In"; enabled: !si.working && user.text !== "" && password.text !== ""; onClicked: si.go() }
    ]
}
