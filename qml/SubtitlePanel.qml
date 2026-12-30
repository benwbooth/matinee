import QtQuick
import QtQuick.Controls.Basic

// The player's audio and subtitles panel (Stremio's): pick the audio
// language and the subtitles, move them earlier or later, sync them to the
// speech automatically, and find more online. Subtitles saved next to the
// file can be synced and their timing saved; the rest are timed live only.
Rectangle {
    id: sp
    property var player: null            // the MpvPlayer
    property var info: null              // the PlayInfo
    property var tracks: []              // mpv's track list
    property string trackLabelFn: ""
    property real delay: 0               // seconds (mpv's sub-delay)
    property bool busy: false
    property string note: ""
    property var offers: null            // search results
    property string lang: ""
    property int syncSeq: 0
    property string activeSyncReq: ""
    onInfoChanged: activeSyncReq = ""
    signal closeRequested()
    width: Math.round(380 * Theme.pt)
    color: Qt.rgba(0.05, 0.05, 0.07, 0.96)
    border.width: 1
    border.color: Qt.rgba(1, 1, 1, 0.08)
    radius: 14

    readonly property var subs: tracks.filter(t => t.type === "sub")
    readonly property var audios: tracks.filter(t => t.type === "audio")
    readonly property int sid: player ? player.sid : 0
    readonly property int aid: player ? player.aid : 0
    readonly property var current: subs.find(t => t.id === sid) || null
    // The saved file behind the chosen subtitles (only those can be synced or have their timing saved).
    readonly property int savedId: {
        if (!current || !current["external-filename"]) return 0
        const m = String(current["external-filename"]).match(/\/api\/subtitles\/saved\/(\d+)\//)
        return m ? parseInt(m[1]) : 0
    }
    readonly property bool onDrive: info !== null && info.method !== undefined && (info.url || "").indexOf("/api/stream/file/") >= 0
    readonly property bool grownUp: App.role === "owner" || App.role === "adult"

    function label(t) {
        const parts = [t.title, t.lang ? t.lang.toUpperCase() : ""].filter(x => x)
        let s = parts.length ? parts.join(" · ") : (t.type === "sub" ? "Subtitles " : "Track ") + t.id
        if (t.forced) s += " (forced)"
        if (t.type === "audio" && t["demux-channel-count"]) s += " · " + t["demux-channel-count"] + " ch"
        return s
    }
    // Size and place, kept for every video (Settings: sub_scale, sub_pos).
    // mpv's sub-scale also scales styled (ASS) and picture (PGS) subtitles.
    readonly property var saved: JSON.parse(App.m ? App.m.settingsJson || "{}" : "{}")
    readonly property real subScale: saved.sub_scale !== undefined ? saved.sub_scale : 1
    readonly property int subPos: saved.sub_pos !== undefined ? saved.sub_pos : 100
    function putStyle(k, v) {
        const n = Object.assign({}, saved); n[k] = v
        App.m.saveSettings(JSON.stringify(n))
    }
    function applyStyle() {
        if (!player) return
        player.setProp("sub-scale", String(subScale))
        player.setProp("sub-pos", String(subPos))
    }
    function setScale(v) {
        v = Math.max(0.1, Math.min(3, Math.round(v * 100) / 100))
        player.setProp("sub-scale", String(v))
        putStyle("sub_scale", v)
        return v
    }
    function setPos(v) {
        v = Math.max(0, Math.min(100, Math.round(v)))
        player.setProp("sub-pos", String(v))
        putStyle("sub_pos", v)
    }
    onSubScaleChanged: applyStyle()
    onSubPosChanged: applyStyle()

    function setDelay(d) {
        delay = Math.round(d * 10) / 10
        player.setProp("sub-delay", String(delay))
    }
    function saveTiming() {
        if (!savedId || delay === 0) return
        busy = true
        Async.send(App.m, "POST", "/api/subtitles/saved/" + savedId + "/shift", { ms: Math.round(delay * 1000) }, msg => {
            busy = false
            player.setProp("sub-delay", "0")
            delay = 0
            player.command(JSON.stringify(["sub-reload", String(sid)]))
            note = "Timing saved to the file. " + msg
        }, e => { busy = false; note = e })
    }
    // A text track inside the file on the drive: Auto Sync saves it beside
    // the file first (as the iPhone app does), then syncs that copy.
    // Played straight from the file, the track is mpv's own; converted or
    // repackaged, the server sends each track as a WebVTT url (info.subtitles).
    readonly property int embeddedIndex: {
        if (!current || !info || !(info.file_id > 0)) return -1
        if (current.external) {
            const m = (info.subtitles || []).find(t => t.url && App.m.url(t.url) === current["external-filename"])
            return m && !m.image && m.codec !== "saved" ? m.index : -1
        }
        if (["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "xsub"].indexOf(current.codec) >= 0) return -1
        return subs.filter(t => !t.external).indexOf(current)
    }
    readonly property bool isImageSub: current !== null && ["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "xsub"].indexOf(current.codec) >= 0
    readonly property bool canStreamSync: !onDrive && current !== null && info !== null && !isImageSub && (current.external ? !!current["external-filename"] : true)
    readonly property bool canSync: savedId > 0 || embeddedIndex >= 0 || canStreamSync
    function autoSync() {
        if (savedId) { syncSaved(savedId, false); return }
        if (embeddedIndex >= 0 && info) {
            busy = true
            note = "Saving the track beside the file…"
            const file = info.file_id, title = info.title_id, lang = String(current.lang || "").toLowerCase()
            Async.send(App.m, "POST", "/api/subtitles/file/" + file + "/extract", { track: embeddedIndex }, () => {
                Async.get(App.m, "/api/subtitles/title/" + title, files => {
                    const f = (files || []).find(x => x.file_id === file)
                    const have = ((f && f.have) || []).filter(h => h.id > 0 && !h.embedded && (!lang || String(h.language).toLowerCase() === lang))
                    const pick = have.filter(h => h.provider === "extracted").sort((a, b) => b.id - a.id)[0] || have.sort((a, b) => b.id - a.id)[0]
                    if (!pick) { busy = false; note = "Couldn't find the saved copy to sync."; return }
                    syncSaved(pick.id, true)
                }, e => { busy = false; note = e })
            }, e => { busy = false; note = e })
            return
        }
        if (!canStreamSync || !App.m) return
        busy = true
        note = "Syncing subtitles to stream audio…"
        const reqId = "ss" + (++syncSeq)
        activeSyncReq = reqId
        const videoUrl = App.m.url(info.url || "")
        const subUrl = current.external ? String(current["external-filename"] || "") : ""
        const embIdx = current.external ? -1 : subs.filter(t => !t.external).indexOf(current)
        const audioIdx = Math.max(0, audios.findIndex(t => t.id === aid))
        const pos = player ? player.position : 0
        const dur = (info && info.duration > 0) ? info.duration : (player ? player.duration : 0)
        App.m.syncStreamSub(reqId, videoUrl, subUrl, embIdx, audioIdx, pos, dur)
    }
    Connections {
        target: App.m
        function onStreamSyncDone(reqId, ok, delaySec, msg) {
            if (sp.activeSyncReq !== "" && reqId !== sp.activeSyncReq) return
            sp.activeSyncReq = ""
            sp.busy = false
            if (ok) {
                sp.setDelay(delaySec)
                sp.note = msg || "Synced to stream speech."
            } else {
                sp.note = msg || "Couldn't sync subtitles to stream audio."
            }
        }
    }
    // add: show the synced copy (a new subtitle file) once it's done.
    function syncSaved(id, add) {
        busy = true
        note = "Syncing to the speech… (a minute or two the first time)"
        Async.send(App.m, "POST", "/api/subtitles/saved/" + id + "/sync", null, msg => {
            busy = false
            player.setProp("sub-delay", "0")
            delay = 0
            if (add) player.command(JSON.stringify(["sub-add", App.m.url("/api/subtitles/saved/" + id + "/vtt"), "select", "Synced", ""]))
            else player.command(JSON.stringify(["sub-reload", String(sid)]))
            note = msg
        }, e => { busy = false; note = e })
    }
    function search() {
        offers = []
        busy = true
        note = ""
        if (onDrive) {
            Async.get(App.m, "/api/subtitles/file/" + info.file_id + "/offers?lang=" + encodeURIComponent(lang), r => { busy = false; offers = r || [] }, e => { busy = false; offers = null; note = e })
        } else {
            // A stream: the online subtitles for what's playing, used as they are.
            Async.get(App.m, "/api/subtitles/search?session=" + info.session, r => {
                busy = false
                offers = (r || []).filter(t => !lang || t.language === lang).map(t => ({ key: "", url: t.url, provider: "OpenSubtitles", language: t.language, release: t.title, score: -1 }))
            }, e => { busy = false; offers = null; note = e })
        }
    }
    function use(o) {
        if (o.url) {
            player.command(JSON.stringify(["sub-add", App.m.url(o.url), "select", o.release || "Online", o.language || ""]))
            offers = null
            note = "Added."
            return
        }
        busy = true
        Async.send(App.m, "POST", "/api/subtitles/file/" + info.file_id + "/download", { key: o.key }, msg => {
            // The new file: add it to the player and switch to it.
            Async.get(App.m, "/api/subtitles/title/" + info.title_id, files => {
                busy = false
                const f = (files || []).find(x => x.file_id === info.file_id)
                const known = sp.subs.map(t => String(t["external-filename"] || ""))
                const fresh = f ? f.have.filter(h => h.id && !known.some(k => k.indexOf("/saved/" + h.id + "/") >= 0)) : []
                const pick = fresh.find(h => h.language === o.language) || fresh[0]
                if (pick) player.command(JSON.stringify(["sub-add", App.m.url("/api/subtitles/saved/" + pick.id + "/vtt"), "select", o.provider + " · " + (o.release || ""), pick.language]))
                offers = null
                note = msg
            }, e => { busy = false; note = e })
        }, e => { busy = false; note = e })
    }

    Flickable {
        id: flick
        anchors.fill: parent
        anchors.margins: 16
        contentHeight: col.height
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
        KineticWheel { flickable: flick; notch: 80 }
        Column {
            id: col
            width: flick.width
            spacing: 10
            Row {
                width: parent.width
                GLabel { width: parent.width - 30; text: "Audio & Subtitles"; font.pixelSize: Theme.title; font.bold: true; color: "white" }
                GButton { iconName: "window-close"; tint: "white"; tip: "Close"; onClicked: sp.closeRequested() }
            }

            // ---- audio ----
            GLabel { visible: sp.audios.length > 1; text: "AUDIO"; color: Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true; font.letterSpacing: 1 }
            Repeater {
                model: sp.audios.length > 1 ? sp.audios : []
                delegate: Choice { required property var modelData; text: sp.label(modelData); on: modelData.id === sp.aid; onClicked: sp.player.setProp("aid", String(modelData.id)) }
            }

            // ---- subtitles ----
            GLabel { text: "SUBTITLES"; color: Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true; font.letterSpacing: 1; topPadding: 4 }
            Choice { text: "Off"; on: sp.sid <= 0; onClicked: sp.player.setProp("sid", "no") }
            Repeater {
                model: sp.subs
                delegate: Choice { required property var modelData; text: sp.label(modelData) + (modelData.external ? "  ·  saved" : ""); on: modelData.id === sp.sid; onClicked: sp.player.setProp("sid", String(modelData.id)) }
            }

            // ---- size and place ----
            Column {
                width: parent.width
                spacing: 6
                GLabel { text: "SIZE"; color: Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true; font.letterSpacing: 1; topPadding: 6 }
                Row {
                    width: parent.width
                    spacing: 6
                    TimeButton { text: "A−"; tip: "Smaller  ([)"; onClicked: sp.setScale(sp.subScale - (sp.subScale > 0.5 ? 0.1 : 0.05)) }
                    GSlider {
                        id: sizeSlider
                        width: parent.width - 2 * Math.round(46 * Theme.pt) - sizeText.width - 18
                        anchors.verticalCenter: parent.verticalCenter
                        from: 0.1; to: 2.5; stepSize: 0.05
                        value: sp.subScale
                        fill: Theme.accent
                        tip: "Subtitle size, for every video"
                        onMoved: sp.setScale(value)
                    }
                    TimeButton { text: "A+"; tip: "Bigger  (])"; onClicked: sp.setScale(sp.subScale + (sp.subScale >= 0.5 ? 0.1 : 0.05)) }
                    GLabel {
                        id: sizeText
                        width: Math.round(44 * Theme.pt)
                        anchors.verticalCenter: parent.verticalCenter
                        horizontalAlignment: Text.AlignRight
                        text: Math.round(sp.subScale * 100) + "%"
                        color: sp.subScale === 1 ? Theme.fgSecondary : "white"
                        font.bold: true
                    }
                }
                GLabel { text: "HEIGHT"; color: Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true; font.letterSpacing: 1; topPadding: 4 }
                Row {
                    width: parent.width
                    spacing: 6
                    TimeButton { text: "↑"; tip: "Higher up the screen"; onClicked: sp.setPos(sp.subPos - 2) }
                    GSlider {
                        width: parent.width - 2 * Math.round(46 * Theme.pt) - sizeText.width - 18
                        anchors.verticalCenter: parent.verticalCenter
                        from: 0; to: 100; stepSize: 1
                        // Right = lower, as mpv counts (100 is the bottom).
                        value: sp.subPos
                        fill: Theme.accent
                        tip: "Where the subtitles sit: left is the top of the screen, right the bottom"
                        onMoved: sp.setPos(value)
                    }
                    TimeButton { text: "↓"; tip: "Lower down the screen"; onClicked: sp.setPos(sp.subPos + 2) }
                    GLabel {
                        width: sizeText.width
                        anchors.verticalCenter: parent.verticalCenter
                        horizontalAlignment: Text.AlignRight
                        text: sp.subPos === 100 ? "Bottom" : sp.subPos + "%"
                        color: sp.subPos === 100 ? Theme.fgSecondary : "white"
                        font.bold: true
                        font.pixelSize: Theme.small
                    }
                }
                PushButton {
                    text: "Reset Size and Height"
                    enabled: sp.subScale !== 1 || sp.subPos !== 100
                    onClicked: { sp.setScale(1); sp.setPos(100) }
                }
            }

            // ---- timing ----
            Column {
                width: parent.width
                spacing: 8
                visible: sp.sid > 0
                GLabel { text: "TIMING"; color: Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true; font.letterSpacing: 1; topPadding: 6 }
                Row {
                    spacing: 6
                    TimeButton { text: "−0.5"; tip: "Show them half a second earlier"; onClicked: sp.setDelay(sp.delay - 0.5) }
                    TimeButton { text: "−0.1"; tip: "A tenth of a second earlier"; onClicked: sp.setDelay(sp.delay - 0.1) }
                    GLabel {
                        width: Math.round(70 * Theme.pt)
                        anchors.verticalCenter: parent.verticalCenter
                        horizontalAlignment: Text.AlignHCenter
                        text: (sp.delay > 0 ? "+" : "") + sp.delay.toFixed(1) + " s"
                        color: sp.delay === 0 ? Theme.fgSecondary : "white"
                        font.bold: true
                    }
                    TimeButton { text: "+0.1"; tip: "A tenth of a second later"; onClicked: sp.setDelay(sp.delay + 0.1) }
                    TimeButton { text: "+0.5"; tip: "Half a second later"; onClicked: sp.setDelay(sp.delay + 0.5) }
                }
                Flow {
                    width: parent.width
                    spacing: 8
                    PushButton { text: "Reset"; enabled: sp.delay !== 0; onClicked: sp.setDelay(0) }
                    PushButton {
                        text: "Save Timing"
                        visible: sp.grownUp
                        enabled: sp.savedId > 0 && sp.delay !== 0 && !sp.busy
                        tip: sp.savedId > 0 ? "Write this timing into the subtitle file, for every device" : "Only for subtitles saved next to the file"
                        onClicked: sp.saveTiming()
                    }
                    PushButton {
                        primary: true
                        text: "Auto Sync"
                        visible: sp.grownUp
                        enabled: sp.canSync && !sp.busy
                        tip: "Line the subtitles up with the speech automatically"
                        onClicked: sp.autoSync()
                    }
                }
            }

            // ---- find more ----
            Column {
                width: parent.width
                spacing: 8
                visible: sp.grownUp && sp.info !== null
                GLabel { text: "FIND MORE"; color: Theme.fgSecondary; font.pixelSize: Theme.caption; font.bold: true; font.letterSpacing: 1; topPadding: 6 }
                Row {
                    spacing: 8
                    GCombo {
                        id: langPick
                        width: Math.round(170 * Theme.pt)
                        tip: "Which language to look for"
                        readonly property var codes: ["", "eng", "spa", "fre", "ger", "ita", "por", "dut", "jpn", "kor", "chi"]
                        model: ["My languages", "English", "Spanish", "French", "German", "Italian", "Portuguese", "Dutch", "Japanese", "Korean", "Chinese"]
                        onActivated: i => sp.lang = codes[i]
                    }
                    PushButton { primary: true; text: "Search"; enabled: !sp.busy; onClicked: sp.search() }
                }
                BusyDots { running: sp.busy }
                GLabel { width: parent.width; visible: sp.note !== ""; text: sp.note; color: Theme.fgSecondary; font.pixelSize: Theme.small; wrapMode: Text.Wrap; elide: Text.ElideNone }
                GLabel { visible: sp.offers !== null && sp.offers.length === 0 && !sp.busy; text: "Nothing found."; color: Theme.fgSecondary }
                Repeater {
                    model: sp.offers || []
                    delegate: Rectangle {
                        required property var modelData
                        width: col.width
                        height: offerCol.implicitHeight + 14
                        radius: 8
                        color: offerHover.hovered ? Qt.rgba(1, 1, 1, 0.1) : Qt.rgba(1, 1, 1, 0.05)
                        HoverHandler { id: offerHover; cursorShape: Qt.PointingHandCursor }
                        TapHandler { onTapped: sp.use(parent.modelData) }
                        Column {
                            id: offerCol
                            x: 10
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width - 20
                            spacing: 2
                            GLabel {
                                text: [String(modelData.language || "").toUpperCase(), modelData.score >= 0 ? modelData.score + "%" : "", modelData.provider, modelData.hi ? "SDH" : "", modelData.forced ? "forced" : ""].filter(x => x).join(" · ")
                                color: modelData.below_minimum ? Theme.fgSecondary : "white"
                                font.weight: Font.DemiBold
                                font.pixelSize: Theme.small
                            }
                            GLabel { width: parent.width; text: modelData.release || ""; color: Theme.fgSecondary; font.pixelSize: Theme.caption; elide: Text.ElideMiddle }
                        }
                        GTip { visible: offerHover.hovered; text: "Use these" + (modelData.matches && modelData.matches.length ? " (matches " + modelData.matches.join(", ") + ")" : "") }
                    }
                }
            }
        }
    }

    component Choice: AbstractButton {
        id: ch
        property bool on: false
        width: col.width
        height: Math.round(32 * Theme.pt)
        hoverEnabled: true
        background: Rectangle { radius: 8; color: ch.on ? Qt.rgba(0.75, 0.09, 0.18, 0.35) : ch.hovered ? Qt.rgba(1, 1, 1, 0.08) : "transparent" }
        contentItem: Row {
            spacing: 8
            leftPadding: 8
            GLabel { anchors.verticalCenter: parent.verticalCenter; width: 14; text: ch.on ? "✓" : ""; color: Theme.accentBright; font.bold: true }
            GLabel { anchors.verticalCenter: parent.verticalCenter; width: col.width - 40; text: ch.text; color: "white" }
        }
    }
    component TimeButton: AbstractButton {
        id: tb
        property string tip: ""
        width: Math.round(46 * Theme.pt)
        height: Math.round(30 * Theme.pt)
        hoverEnabled: true
        background: Rectangle { radius: 8; color: tb.down ? Theme.accent : tb.hovered ? Qt.rgba(1, 1, 1, 0.16) : Qt.rgba(1, 1, 1, 0.08) }
        contentItem: GLabel { text: tb.text; color: "white"; horizontalAlignment: Text.AlignHCenter; font.pixelSize: Theme.small; font.bold: true }
        GTip { visible: tb.hovered; text: tb.tip }
    }
}
