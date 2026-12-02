import QtQuick
import QtQuick.Controls.Basic

// A step-by-step guide to a free TMDB or OMDb key: open the site, paste the
// key, and the server checks it before saving it (POST /api/keys/check).
Sheet {
    id: kg
    property string service: "tmdb"
    // Called with no arguments after the key is saved.
    property var saved: null
    readonly property var guide: ({
        tmdb: {
            name: "TMDB", key: "tmdb.api_key",
            gives: "The full cast with photos, who made it, where it streams (Netflix, Prime Video…) and a richer Discover page.",
            url: "https://www.themoviedb.org/settings/api", urlLabel: "Open TMDB's API Page",
            steps: [
                "Sign up at themoviedb.org (free) and confirm the email it sends you.",
                "Open your API settings (the button below) and click “Create” or “Request an API key”. Pick “Developer”.",
                "Accept the terms and fill in the short form: type of use “Personal”, application name “Matinee”, URL “" + kg.address + "”, and a sentence such as “Personal media server”.",
                "Copy the “API Key” (32 letters and numbers), not the much longer “API Read Access Token”.",
                "Paste it below and click Check and Save."
            ]
        },
        omdb: {
            name: "OMDb", key: "omdb.api_key",
            gives: "Rotten Tomatoes and Metacritic scores beside IMDb's on title pages.",
            url: "https://www.omdbapi.com/apikey.aspx", urlLabel: "Open OMDb's Key Page",
            steps: [
                "Open OMDb's key page (the button below), choose “FREE! (1,000 daily limit)”, and fill in your email, name and “Personal media server” as the use.",
                "OMDb emails you the key with an activation link. Click the link first: the key doesn't work until you do.",
                "Copy the key (8 letters and numbers) from the email.",
                "Paste it below and click Check and Save."
            ]
        }
    })[service] || ({ name: "", key: "", gives: "", url: "", urlLabel: "", steps: [] })
    // This server's address (TMDB's form wants a real web address).
    readonly property string address: App.m ? String(App.m.server).replace(/\/+$/, "") : ""
    property bool busy: false
    property string error: ""

    function openFor(s, done) {
        service = s
        saved = done || null
        field.text = ""
        error = ""
        busy = false
        open()
        field.forceActiveFocus()
    }
    function check() {
        const k = field.text.trim()
        if (!k || busy) return
        busy = true
        error = ""
        Async.send(App.m, "POST", "/api/keys/check", { service: service, key: k }, msg => {
            const edit = {}
            edit[kg.guide.key] = k
            Async.send(App.m, "PATCH", "/api/settings", edit, list => {
                kg.busy = false
                App.toast(msg + " Saved.")
                if (kg.saved) kg.saved(list)
                kg.close()
            }, e => { kg.busy = false; kg.error = e })
        }, e => { kg.busy = false; kg.error = e })
    }

    title: "Get a Free " + guide.name + " Key"
    message: guide.gives

    Column {
        width: parent.width
        spacing: 8
        Repeater {
            model: kg.guide.steps
            delegate: Row {
                required property string modelData
                required property int index
                width: parent.width
                spacing: 10
                Rectangle {
                    width: 22; height: 22; radius: 11
                    color: Theme.accent
                    GLabel { anchors.centerIn: parent; text: index + 1; color: "white"; font.bold: true; font.pixelSize: Theme.caption }
                }
                GLabel { width: parent.width - 32; text: modelData; wrapMode: Text.Wrap; elide: Text.ElideNone }
            }
        }
    }
    PushButton {
        text: kg.guide.urlLabel + " ↗"
        onClicked: Qt.openUrlExternally(kg.guide.url)
        tip: kg.guide.url
    }
    GField {
        id: field
        width: parent.width
        placeholderText: "Paste your " + kg.guide.name + " key here"
        onAccepted: kg.check()
    }
    GLabel {
        visible: kg.error !== ""
        width: parent.width
        text: kg.error
        color: "#ff8a99"
        wrapMode: Text.Wrap
        elide: Text.ElideNone
    }
    buttons: [
        PushButton { text: "Cancel"; onClicked: kg.close() },
        PushButton { primary: true; text: kg.busy ? "Checking…" : "Check and Save"; enabled: !kg.busy && field.text.trim() !== ""; onClicked: kg.check() }
    ]
}
