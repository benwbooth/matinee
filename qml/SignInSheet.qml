import QtQuick
import QtQuick.Controls.Basic

// Sign in to a Matinee server: its address, a user name and password. The
// session is kept in the keyring, so this is needed once per computer.
// A server nobody has set up yet asks for its first account (the owner).
Sheet {
    id: si
    property bool working: false
    property string error: ""
    // The server at the address typed: "" not asked yet, "checking", "ok",
    // "setup" (no accounts yet), "unreachable".
    property string serverState: ""
    readonly property bool setup: serverState === "setup"
    title: setup ? "Set up Matinee" : "Sign in to Matinee"
    message: setup ? "This Matinee server has no accounts yet. Create yours: it's the owner account, which runs the server and sets up everyone else."
                   : "Use the same user name and password as on the Matinee web page."
    closePolicy: Popup.NoAutoClose
    onAboutToShow: {
        error = ""
        // The saved server, else this computer's default (MATINEE_DEFAULT_SERVER
        // and MATINEE_DEFAULT_USER, set by the launcher), else this machine.
        server.text = App.m.server || App.m.env("MATINEE_DEFAULT_SERVER") || "http://localhost:8797"
        if (!user.text) user.text = App.m.env("MATINEE_DEFAULT_USER")
        password.text = ""
        confirm.text = ""
        check()
        Qt.callLater(() => (user.text ? password : user).forceActiveFocus())
    }
    function check() {
        const typed = server.text.trim()
        if (!typed) { serverState = ""; return }
        serverState = "checking"
        Async.call(App.m, k => App.m.probe(k, typed), r => {
            if (typed !== server.text.trim()) return
            if (r.ok) serverState = r.data && r.data.needs_setup ? "setup" : "ok"
            else serverState = "unreachable"
            if (serverState === "unreachable") error = r.error
            else if (error.indexOf("Can't reach") === 0) error = ""
        })
    }
    Timer { id: checkTimer; interval: 600; onTriggered: si.check() }
    readonly property bool ready: !working && user.text !== "" && password.text !== ""
        && (!setup || (name.text.trim() !== "" && password.text === confirm.text && password.text.length >= 8))
    function go() {
        if (!ready) return
        working = true
        error = ""
        Async.call(App.m, k => App.m.signIn(k, server.text, user.text.trim().toLowerCase(), password.text, setup ? name.text : ""), r => {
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
        onTextEdited: { si.serverState = ""; checkTimer.restart() }
        onAccepted: (si.setup ? name : user).forceActiveFocus()
    }
    GLabel { visible: si.setup; text: "Your name"; font.pixelSize: Theme.small; color: Theme.fgSecondary }
    GField { id: name; visible: si.setup; width: parent.width; placeholderText: "Ben"; tip: "How Matinee shows you to others"; onAccepted: user.forceActiveFocus() }
    GLabel { text: "User name"; font.pixelSize: Theme.small; color: Theme.fgSecondary }
    GField {
        id: user
        width: parent.width
        tip: si.setup ? "Lowercase letters, digits, '.', '-' and '_'" : ""
        onAccepted: password.forceActiveFocus()
    }
    GLabel { text: "Password"; font.pixelSize: Theme.small; color: Theme.fgSecondary }
    GField {
        id: password
        width: parent.width
        echoMode: TextInput.Password
        placeholderText: si.setup ? "At least 8 characters" : ""
        onAccepted: si.setup ? confirm.forceActiveFocus() : si.go()
    }
    GLabel { visible: si.setup; text: "Password again"; font.pixelSize: Theme.small; color: Theme.fgSecondary }
    GField { id: confirm; visible: si.setup; width: parent.width; echoMode: TextInput.Password; onAccepted: si.go() }
    GLabel {
        width: parent.width
        visible: si.setup && confirm.text !== "" && confirm.text !== password.text
        text: "The two passwords aren't the same."
        color: Theme.danger
        font.pixelSize: Theme.small
    }
    GLabel {
        width: parent.width
        visible: si.error !== ""
        text: si.error
        color: Theme.danger
        wrapMode: Text.Wrap
        elide: Text.ElideNone
    }
    buttons: [
        BusyDots { anchors.verticalCenter: parent.verticalCenter; running: si.working || si.serverState === "checking" },
        PushButton { text: "Quit"; tip: "Close Matinee"; onClicked: Qt.quit() },
        PushButton {
            primary: true
            text: si.setup ? "Create Account" : "Sign In"
            tip: si.setup ? "Create the owner account and sign in" : ""
            enabled: si.ready
            onClicked: si.go()
        }
    ]
}
