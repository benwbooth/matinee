import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window
import MatineeMpv
import Matinee

// The player: mpv plays the file straight from the server (direct play, any
// container or codec, hardware decoding), with resume points written back,
// subtitles saved on the server, Auto Crop and Up Next.
//
// Keys: Space/K pause, ←/→ 10 s, J/L 10 s, ↑/↓ volume, M mute, F full
// screen, C Auto Crop, S subtitles, A audio, N next episode, Esc back.
Item {
    id: pv
    property var info: null                  // PlayInfo from POST /api/play
    property var request: null               // what was asked for
    // Which ask is current: answers to an older one are dropped. (A counter,
    // not the request object: a var property doesn't keep object identity.)
    property int asking: 0
    // Brought back after a restart: open where it was, paused.
    property bool startPaused: false
    property bool pauseOnPicture: false
    // What to save so a restart comes back here: the request and where it got to.
    function snapshot() {
        if (!request || !info) return null
        return { request: request, position: position }
    }
    property string requestKey: ""
    property real offset: 0                  // HLS streams start partway in
    // Premiumize is fetching the release for this stream: {name, progress}.
    property var fetching: null
    // Asked the server, no answer yet: the player shows "Starting…" at once.
    property bool starting: false
    // Couldn't start: shown in the player until you go back.
    property string failure: ""
    property bool active: info !== null || fetching !== null || starting || failure !== ""
    property bool cropped: cropBox !== null
    // The picture without its bars, as fractions of the frame {x, y, w, h}.
    property var cropBox: null
    readonly property real videoAspect: mp.videoWidth > 0 && mp.videoHeight > 0 ? mp.videoWidth / mp.videoHeight : 16 / 9
    // Auto Crop is a press, not a setting (Ben 2026-12-03): pressed, it
    // looks at the picture for about a second and crops; pressed again (or
    // a new video) shows the whole picture. Nothing is remembered.
    // autoCrop: looking, or cropped.
    property bool autoCrop: false
    property real lastReport: -1
    property bool ending: false
    property int reconnectTries: 0
    property real reconnectAt: 0
    // Where playback really is (kept while mpv is stopping or loading,
    // when its own position reads 0).
    property real position: 0
    readonly property real total: info && info.duration > 0 ? info.duration : offset + mp.duration
    readonly property var tracks: { try { return JSON.parse(mp.tracks || "[]") } catch (e) { return [] } }
    readonly property var subTracks: tracks.filter(t => t.type === "sub")
    readonly property var audioTracks: tracks.filter(t => t.type === "audio")
    // Motion: "off" (original fps), "smooth" (mpv GPU interpolation), or
    // "framegen" (RIFE neural frame generation via VapourSynth on Vulkan).
    readonly property string motionMode: {
        try {
            const m = (JSON.parse(App.m ? App.m.settingsJson || "{}" : "{}") || {}).motion || "off"
            return (m === "smooth" || m === "framegen") ? m : "off"
        } catch (e) { return "off" }
    }
    readonly property bool framegenAvailable: App.m ? (App.m.env("MATINEE_FRAMEGEN_SCRIPT") !== "" && App.m.env("MATINEE_RIFE_DIR") !== "") : false
    readonly property string effectiveMotion: motionMode === "framegen" && !framegenAvailable ? "smooth" : motionMode
    onEffectiveMotionChanged: if (info) applyMotion()
    function applyMotion() {
        const hz = Screen.refreshRate
        if (hz > 0) mp.setProp("display-fps-override", String(Math.round(hz * 1000) / 1000))
        const envHwdec = App.m ? App.m.env("MATINEE_PLAYER_HWDEC") : ""
        if (effectiveMotion === "framegen") {
            // VapourSynth needs frames in system memory; auto-copy keeps VA-API decode.
            // Keep video-sync=audio and interpolation=no: display-resample +
            // interpolation on top of vf=vapoursynth causes severe A/V drift.
            mp.setProp("hwdec", envHwdec || "auto-copy")
            mp.setProp("interpolation", "no")
            mp.setProp("video-sync", "audio")
            mp.setProp("vf", "vapoursynth=" + App.m.env("MATINEE_FRAMEGEN_SCRIPT") + ":buffered-frames=20:concurrent-frames=16")
        } else if (effectiveMotion === "smooth") {
            mp.setProp("vf", "")
            mp.setProp("hwdec", envHwdec || "vulkan-copy,auto-safe")
            mp.setProp("video-sync", "display-resample")
            mp.setProp("interpolation", "yes")
            mp.setProp("tscale", "oversample")
        } else {
            mp.setProp("vf", "")
            mp.setProp("hwdec", envHwdec || "vulkan-copy,auto-safe")
            mp.setProp("interpolation", "no")
            mp.setProp("video-sync", "audio")
        }
    }
    function setMotion(mode) {
        if (!App.m) return
        let s = {}
        try { s = JSON.parse(App.m.settingsJson || "{}") || {} } catch (e) {}
        s.motion = mode
        App.m.saveSettings(JSON.stringify(s))
        if (info) applyMotion()
        const label = mode === "framegen" ? "Frame generation (RIFE)" : mode === "smooth" ? "Smooth motion" : "Off"
        toast.show("Motion: " + label)
    }
    signal closed()
    signal titleOpened(int id)

    // ---- starting and stopping ----
    function caps() {
        // mpv decodes everything; the screen decides the useful height.
        const h = Screen.height * Screen.devicePixelRatio
        return { h264: true, hevc: true, av1: true, vp9: true, aac: true, ac3: true, eac3: true, opus: true, flac: true,
                 hdr: true, mkv: true, max_height: h >= 2000 ? 0 : Math.max(1080, h), max_bitrate: 0 }
    }
    function play(req, isReconnect) {
        if (!isReconnect) { reconnectTries = 0; reconnectAt = 0 }
        else { fetching = null; fetchRetry.stop() }
        const key = JSON.stringify(req)
        if (key !== requestKey) fetching = null
        requestKey = key
        request = req
        const n = ++asking
        countdown.stop()
        upNext.visible = false
        failure = ""
        if (!fetching) starting = true
        if (info) stop(false)
        startWatch.restart()
        const body = Object.assign({ caps: caps() }, req)
        console.warn("matinee play: asking", JSON.stringify(req))
        Async.send(App.m, "POST", "/api/play", body, i => {
            if (n !== asking) { console.warn("matinee play: answer for an older request, ignored"); return }
            startWatch.stop()
            starting = false
            // Not cached yet: Premiumize fetches it into the cloud (nothing
            // goes on the drive); ask again until it's there.
            if (i && i.fetching) { fetching = i; fetchRetry.restart(); return }
            fetching = null
            start(i)
        }, e => {
            console.warn("matinee play: failed:", e)
            if (n !== asking) return
            startWatch.stop()
            fail(e)
        })
    }
    function fail(e) {
        starting = false
        fetching = null
        fetchRetry.stop()
        failure = e || "Something went wrong."
    }
    // No answer at all: say so rather than wait for ever.
    Timer { id: startWatch; interval: 60000; onTriggered: if (pv.starting && !pv.info) { console.warn("matinee play: no answer in 60 s"); pv.fail("Matinee didn't answer in a minute. Try again, or pick another stream.") } }
    Timer { id: fetchRetry; interval: 4000; onTriggered: if (pv.fetching && pv.request) pv.play(pv.request) }
    // Keep paused playback sessions alive on the server (120 s idle timeout).
    Timer {
        id: keepaliveTimer
        interval: 45000
        repeat: true
        running: pv.info !== null && mp.paused && !pv.ending
        onTriggered: pv.report(false)
    }
    function start(i) {
        console.warn("matinee play: got", i ? i.method : "nothing", i ? i.url : "", "start", i ? i.start : "", "resume", i ? i.resume : "")
        if (!i || !i.url) { fail("The server's answer had nothing to play."); return }
        info = i
        offset = i.hls ? i.start : 0
        cropBox = null
        subPanel.delay = 0
        subPanel.offers = null
        subPanel.note = ""
        cropTimer.stop()
        autoCrop = false
        lastReport = -1
        ending = false
        const resume = request && request.start !== undefined && request.start !== null ? request.start : (i.resume || 0)
        position = Math.max(0, resume)
        mp.setProp("http-header-fields", App.m.authHeader())
        mp.setProp("start", i.hls ? "0" : String(Math.max(0, resume)))
        // The person's subtitles from the start, never just the file's default
        // track (a MULTi release flags French): the file's own picked track by
        // its place among the file's subtitles (mpv's sid), else none for now.
        mp.setProp("sid", String(embeddedSid(i)))
        // Brought back after a restart: plays until the first picture, then pauses.
        pauseOnPicture = startPaused
        startPaused = false
        mp.setProp("pause", "no")
        applyMotion()
        subPanel.applyStyle()
        liftSubtitles()
        App.m.inhibitIdle(true)
        if (view.ready) load()
    }
    function load() {
        if (!info) return
        console.warn("matinee play: loading", App.m.url(info.url))
        mp.command(JSON.stringify(["loadfile", App.m.url(info.url), "replace"]))
    }
    function hasPick(i) { return i && i.subtitle_pick !== null && i.subtitle_pick !== undefined }
    // mpv numbers a file's subtitle streams 1, 2, ... in order: the pick's
    // number when it's one of the file's own and played as it is, else "no".
    function embeddedSid(i) {
        if (!hasPick(i) || i.method !== "direct") return "no"
        const own = (i.subtitles || []).filter(s => s.codec !== "saved" && s.index < 1000).map(s => s.index).sort((a, b) => a - b)
        const n = own.indexOf(i.subtitle_pick)
        return n >= 0 ? n + 1 : "no"
    }
    // Saved subtitles (and, for remuxed streams, the file's own) as tracks;
    // the picked one is switched on. With nothing in the person's language,
    // the best one online is fetched and switched on straight away.
    function addSubtitles() {
        let picked = hasPick(info) && embeddedSid(info) !== "no"
        for (const s of info.subtitles || []) {
            if (!s.url || s.image) continue
            if (info.method === "direct" && s.codec !== "saved") continue
            const mine = hasPick(info) && s.index === info.subtitle_pick
            if (mine) picked = true
            mp.command(JSON.stringify(["sub-add", App.m.url(s.url), mine ? "select" : "auto", s.title || s.language || "Subtitles", s.language || ""]))
        }
        const want = info.subtitle_language || ""
        if (picked || !want) return
        const i = info
        const q = i.method === "direct" && !(request && request.source) ? "file_id=" + i.file_id : "session=" + i.session
        Async.get(App.m, "/api/subtitles/search?" + q, list => {
            if (pv.info !== i || mp.sid > 0) return   // moved on, or picked by hand meanwhile
            const best = (list || []).find(o => o.language === want && o.url)
            if (!best) return
            const off = i.start > 0 && i.hls ? "?offset=" + i.start.toFixed(3) : ""
            mp.command(JSON.stringify(["sub-add", App.m.url(best.url + off), "select", best.title || "Online", best.language]))
            toast.show("Subtitles: " + (best.title || "found online"))
        }, () => {})
    }
    function report(ended) {
        if (!info) return
        if (total <= 0 && !info.session) return
        if (position <= 0 && !ended && !info.session) return
        const pos = position > 0 ? position : (info.resume > 0 ? info.resume : 0)
        lastReport = pos
        Async.send(App.m, "POST", "/api/progress", { file_id: info.file_id, position: pos, duration: total, ended: ended === true, session: info.session }, null, () => {})
    }
    function stop(leave) {
        countdown.stop()
        upNext.visible = false
        if (!info && (fetching || starting || failure)) {
            fetching = null; fetchRetry.stop(); starting = false; failure = ""; startWatch.stop(); request = null; requestKey = ""; asking++
            if (leave !== false) closed()
            return
        }
        if (!info) return
        // The last resume point goes with the stop, so it can't arrive after
        // the stream is gone.
        const at = !ending && total > 0 && position > 0 && Math.abs(position - lastReport) >= 1
            ? "?file_id=" + info.file_id + "&position=" + position + "&duration=" + total : ""
        const s = info.session
        Async.send(App.m, "DELETE", "/api/play/" + s + at, null, null, () => {})
        mp.command(JSON.stringify(["stop"]))
        App.m.inhibitIdle(false)
        info = null
        if (leave !== false) {
            fetching = null; fetchRetry.stop(); starting = false; failure = ""; startWatch.stop()
            closed()
        }
    }
    function setMpv(name, value) { mp.setProp(name, value) }       // tests
    function setSubScale(v) { subPanel.setScale(v) }                // tests
    function showSubtitles() { subPanel.visible = true; poke() }   // tests
    function showInfo() { infoPanel.visible = true; poke() }        // tests
    function seekBy(s) {
        const next = position + s
        position = total > 0 ? Math.max(0, Math.min(total, next)) : Math.max(0, next)
        mp.command(JSON.stringify(["seek", String(s), "relative"]))
        poke()
    }
    function seekTo(abs) {
        const target = total > 0 ? Math.max(0, Math.min(total, abs)) : Math.max(0, abs)
        position = target
        mp.command(JSON.stringify(["seek", String(Math.max(0, target - offset)), "absolute"]))
        poke()
    }
    // mpv flips it itself: reading mp.paused first (it lags a moment) made
    // quick presses pause twice or do nothing.
    function togglePause() { mp.command(JSON.stringify(["cycle", "pause"])); poke() }
    function playNext() {
        if (!info || !info.next_episode) return
        const next = info.next_episode
        report(true)
        ending = true
        // Streaming a pack: the next episode plays from the same release.
        const req = { episode_id: next, title_id: info.title_id }
        if (info.next_source) req.source = info.next_source
        play(req)
    }

    // ---- Auto Crop (Ben's Jellyfin patch): three looks at the picture
    // ~350 ms apart, the widest picture of them (a dark scene can't fake
    // bars), only crops that leave over half the picture and are even on
    // both sides; the picture is then framed without its bars (mpv's
    // video-crop blanks the render API's picture). The looks are raw
    // screenshots (mp.detectBars): a cropdetect filter can't take hardware-
    // decoded frames, and mpv dropped it ("Impossible to convert between
    // the formats", 2026-12-03). ----
    property var cropAcc: null
    property int cropSamples: 0
    function detectCrop() {
        if (!info || cropped) return
        cropSamples = 0
        cropAcc = null
        cropTimer.restart()
    }
    // The crop button / C: crop now, or show the whole picture again.
    function toggleAutoCrop() {
        if (autoCrop) {
            cropTimer.stop()
            autoCrop = false
            cropBox = null
            toast.show("Showing the whole picture.")
            return
        }
        if (!info) return
        autoCrop = true
        toast.show("Auto Crop: looking for black bars…")
        detectCrop()
    }
    Timer {
        id: cropTimer
        interval: 350
        onTriggered: mp.detectBars("crop")
    }
    Connections {
        target: mp
        function onPropertyReply(key, json) {
            if (key !== "crop" || !pv.info || pv.cropped || !pv.autoCrop) return
            let md = {}
            try { md = JSON.parse(json) || {} } catch (e) {}
            const w = Number(md["lavfi.cropdetect.w"]), h = Number(md["lavfi.cropdetect.h"])
            const x = Number(md["lavfi.cropdetect.x"]), y = Number(md["lavfi.cropdetect.y"])
            if (w > 0 && h > 0) {
                const a = pv.cropAcc
                pv.cropAcc = a ? { x0: Math.min(a.x0, x), y0: Math.min(a.y0, y), x1: Math.max(a.x1, x + w), y1: Math.max(a.y1, y + h), vw: a.vw, vh: a.vh }
                               : { x0: x, y0: y, x1: x + w, y1: y + h, vw: Number(md.frame_w) || 0, vh: Number(md.frame_h) || 0 }
            }
            if (++pv.cropSamples < 3) { cropTimer.restart(); return }
            const c = pv.cropAcc
            const none = () => { pv.autoCrop = false; toast.show("No black bars to trim.") }
            if (!c) { none(); return }
            const vw = c.vw || (pv.info.width || mp.videoWidth), vh = c.vh || (pv.info.height || mp.videoHeight)
            const cx = c.x0, cy = c.y0, cw = c.x1 - c.x0, ch = c.y1 - c.y0
            // Nothing to trim, or so much it can't be bars.
            if (vw <= 0 || vh <= 0 || cw < vw / 2 || ch < vh / 2 || (cw >= vw - 2 && ch >= vh - 2)) { none(); return }
            // One-sided "bars" are dark picture, not letterboxing.
            if (Math.abs(cy - (vh - ch - cy)) > vh * 0.01 && ch < vh - 2) { none(); return }
            if (Math.abs(cx - (vw - cw - cx)) > vw * 0.01 && cw < vw - 2) { none(); return }
            pv.cropBox = { x: cx / vw, y: cy / vh, w: cw / vw, h: ch / vh }
            toast.show("Cropped: black bars trimmed.")
        }
        function onMpvEvent(name, data) {
            if (name === "file-loaded") {
                pv.liftSubtitles()
                pv.addSubtitles()
            } else if (name === "end-file") {
                const d = JSON.parse(data)
                if (d.reason === "error" && pv.info) { Async.onError("Playback stopped: " + (d.error || "the file couldn't be read")); pv.stop() }
            }
        }
        function onEofChanged() {
            if (!mp.eof || !pv.info || pv.ending) return
            const rem = pv.total > 0 ? (pv.total - pv.position) : 0
            const premature = pv.total > 120 && rem > 90 && (pv.position / pv.total) < 0.85
            if (premature) {
                const at = Math.max(0, pv.position - 2)
                if (pv.request && pv.reconnectTries < 3) {
                    pv.reconnectTries = pv.reconnectTries + 1
                    pv.reconnectAt = at
                    toast.show("Stream interrupted — reconnecting…")
                    const nextReq = Object.assign({}, pv.request, { start: at })
                    pv.play(nextReq, true)
                } else {
                    const nextReq = pv.request ? Object.assign({}, pv.request, { start: at }) : null
                    pv.failure = "Stream interrupted — click Try Again to resume."
                    pv.stop(false)
                    pv.request = nextReq
                }
                return
            }
            pv.ending = true
            pv.report(true)
            if (pv.info.next_episode) upNext.start()
            else pv.stop()
        }
        function onPositionChanged() {
            if (!pv.info || mp.idle || mp.duration <= 0) return
            pv.position = pv.offset + mp.position
            if (pv.reconnectTries > 0 && pv.position >= pv.reconnectAt + 15) pv.reconnectTries = 0
            if (pv.pauseOnPicture && mp.position > 0) { pv.pauseOnPicture = false; mp.setProp("pause", "yes"); pv.poke() }
            if (Math.abs(pv.position - pv.lastReport) >= 10) pv.report(false)
        }
        function onPausedChanged() { if (pv.info && mp.paused) pv.report(false); App.m.inhibitIdle(pv.info !== null && !mp.paused) }
    }

    // ---- the picture ----
    Rectangle { anchors.fill: parent; color: "black" }
    MpvPlayer {
        id: mp
        // mpv's warnings and errors go to the log (journal), so a video that
        // won't start says why.
        onLogMessage: (level, text) => console.warn("matinee mpv " + level + ": " + text)
    }
    // The picture. Auto Crop sizes and moves it so the bars fall outside
    // this clipped box (as the web player does with CSS): no mpv reconfig,
    // so nothing flickers and hardware decoding stays on.
    Item {
        id: frame
        anchors.fill: parent
        clip: true
        MpvGlView {
            id: view
            handle: mp.handle
            onReadyChanged: { console.warn("matinee play: picture ready", ready); if (ready) pv.load() }
            readonly property var c: pv.cropBox
            // The part of the picture to show, scaled to fit the box.
            readonly property real k: c ? Math.min(frame.width / (c.w * pv.videoAspect), frame.height / c.h) : 1
            width: c ? pv.videoAspect * k : frame.width
            height: c ? k : frame.height
            x: c ? (frame.width - c.w * width) / 2 - c.x * width : 0
            y: c ? (frame.height - c.h * height) / 2 - c.y * height : 0
        }
    }
    BusyDots { anchors.centerIn: parent; color: "white"; running: pv.failure === "" && (pv.starting || pv.fetching !== null || (pv.info !== null && (mp.buffering || mp.idle))) }
    GLabel {
        anchors.centerIn: parent
        anchors.verticalCenterOffset: 40
        visible: pv.starting && pv.fetching === null
        color: Qt.rgba(1, 1, 1, 0.8)
        text: "Starting…"
        font.pixelSize: Theme.title
    }
    Column {
        anchors.centerIn: parent
        width: Math.min(parent.width - 80, Math.round(560 * Theme.pt))
        spacing: 12
        visible: pv.failure !== ""
        z: 5
        GLabel { anchors.horizontalCenter: parent.horizontalCenter; text: "Can't play this"; color: "white"; font.pixelSize: Theme.title; font.bold: true }
        GLabel { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: pv.failure; color: Qt.rgba(1, 1, 1, 0.75); wrapMode: Text.Wrap; elide: Text.ElideNone; maximumLineCount: 6 }
        Row {
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: 10
            PushButton { text: "Back"; onClicked: pv.stop() }
            PushButton { primary: true; text: "Try Again"; visible: pv.request !== null; onClicked: { const r = pv.request; pv.request = null; pv.play(r) } }
        }
    }
    Column {
        anchors.centerIn: parent
        anchors.verticalCenterOffset: 40
        spacing: 6
        visible: pv.fetching !== null
        GLabel {
            anchors.horizontalCenter: parent.horizontalCenter
            color: "white"
            text: pv.fetching ? "Premiumize is fetching it (" + Math.round((pv.fetching.progress || 0) * 100) + "%)" : ""
            font.pixelSize: Theme.title
        }
        GLabel {
            anchors.horizontalCenter: parent.horizontalCenter
            color: Qt.rgba(1, 1, 1, 0.7)
            text: "It plays as soon as it's there. Nothing is saved on the drive."
        }
    }

    // ---- controls: shown on mouse movement, hidden after 3 s ----
    property bool controlsShown: true
    // Subtitles stay above the controls while they show (Ben: never on top
    // of them). mpv draws them in the picture item (`view`), whose bottom
    // is below the window's when Auto Crop enlarges it; sub-margin-y counts
    // in a 720-line frame of that item. Set again on everything that moves
    // either: the controls starting out shown never fired a change, so the
    // subtitles sat on the seek bar until the controls had hidden once.
    // Controls hidden: a clear gap above the window's edge (24 px left the
    // descenders of large subtitles touching it on Ben's screen).
    readonly property real subLiftPx: (controlsShown ? bottom.height + 8 : Math.max(24, Math.round(frame.height * 0.045))) + Math.max(0, view.y + view.height - frame.height)
    // mpv scales the margin by sub-scale too (Settings' subtitle size: Ben's
    // 45% put them back on the controls), so it's divided by it here.
    function liftSubtitles() {
        if (view.height <= 0) return
        const scale = Math.max(0.1, subPanel.subScale)
        mp.setProp("sub-margin-y", String(Math.min(600, Math.max(22, Math.round(subLiftPx / view.height * 720 / scale)))))
    }
    onSubLiftPxChanged: liftSubtitles()
    Connections {
        target: subPanel
        function onSubScaleChanged() { pv.liftSubtitles() }
    }
    Connections {
        target: view
        function onHeightChanged() { pv.liftSubtitles() }
    }
    function poke() { controlsShown = true; hideTimer.restart() }
    Timer { id: hideTimer; interval: 3000; onTriggered: if (!mp.paused && !anyMenu && !seek.pressed) pv.controlsShown = false }
    readonly property bool anyMenu: subMenu.visible || audioMenu.visible || subPanel.visible
    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: pv.controlsShown ? Qt.ArrowCursor : Qt.BlankCursor
        acceptedButtons: Qt.LeftButton
        onPositionChanged: pv.poke()
        onPressed: pv.forceActiveFocus()
        // A click pauses at once; a double-click's second press flips it
        // back (two atomic flips) and toggles full screen.
        onClicked: pv.togglePause()
        onDoubleClicked: { pv.togglePause(); pv.toggleFullScreen() }
        // Dragging anywhere on the video or top bar moves the window (when not
        // fullscreen), matching ChromeTitleArea's DragHandler pattern.
        DragHandler {
            target: null
            acceptedButtons: Qt.LeftButton
            grabPermissions: PointerHandler.CanTakeOverFromAnything
            onActiveChanged: {
                if (!active) return
                const w = pv.Window.window
                if (!w || w.visibility === Window.FullScreen) return
                if (w.visibility === Window.Maximized) w.showNormal()
                w.startSystemMove()
            }
        }
    }
    function toggleFullScreen() {
        const w = pv.Window.window
        if (!w) return
        if (w.visibility === Window.FullScreen) w.showNormal(); else w.showFullScreen()
    }

    // Top: back and the title.
    Rectangle {
        anchors.top: parent.top
        width: parent.width
        height: 90
        opacity: pv.controlsShown ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 200 } }
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.rgba(0, 0, 0, 0.7) }
            GradientStop { position: 1; color: "transparent" }
        }
        GButton {
            x: 16; y: 16
            iconName: "go-previous"
            tint: "white"
            tip: "Back to the library  (Esc)"
            onClicked: pv.stop()
        }
        Column {
            x: 60; y: 14
            GLabel { text: pv.info ? pv.info.title : ""; color: "white"; font.pixelSize: Theme.title; font.bold: true }
            GLabel { text: pv.info && pv.info.subtitle ? pv.info.subtitle : ""; color: Qt.rgba(1, 1, 1, 0.75); visible: text !== "" }
        }
    }

    // Bottom: seek bar and buttons.
    Rectangle {
        id: bottom
        anchors.bottom: parent.bottom
        width: parent.width
        // Margin, seek bar, a clear gap, the buttons, margin (scaled like the buttons).
        height: Math.round((16 + 24 + 22 + 48 + 16) * Theme.pt)
        opacity: pv.controlsShown ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 200 } }
        gradient: Gradient {
            GradientStop { position: 0; color: "transparent" }
            GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.75) }
        }
        Row {
            id: seekRow
            x: 20
            y: Math.round(16 * Theme.pt)
            height: Math.round(24 * Theme.pt)
            width: parent.width - 40
            spacing: 12
            GLabel { id: elapsed; anchors.verticalCenter: parent.verticalCenter; text: App.clock(seek.pressed && seek.pendingSeek >= 0 ? seek.pendingSeek : pv.position); color: "white"; font.features: { "tnum": 1 }; elide: Text.ElideNone }
            GSlider {
                // The arrow keys seek ±10 s (Keys below): a focused slider
                // took them for itself (a nudge of its own).
                focusPolicy: Qt.NoFocus
                id: seek
                property real pendingSeek: -1
                // Whatever the two times leave (they grow with hours).
                width: parent.width - elapsed.implicitWidth - remaining.implicitWidth - 2 * parent.spacing
                anchors.verticalCenter: parent.verticalCenter
                from: 0
                to: Math.max(1, pv.total)
                value: pressed && pendingSeek >= 0 ? pendingSeek : pv.position
                tip: "Drag to jump"
                fill: Theme.accent
                onMoved: { pendingSeek = value; pv.poke() }
                onPressedChanged: {
                    if (pressed) {
                        pendingSeek = value
                        pv.poke()
                    } else if (pendingSeek >= 0) {
                        const target = pendingSeek
                        pendingSeek = -1
                        pv.seekTo(target)
                    }
                }
            }
            GLabel { id: remaining; anchors.verticalCenter: parent.verticalCenter; text: "−" + App.clock(Math.max(0, pv.total - (seek.pressed && seek.pendingSeek >= 0 ? seek.pendingSeek : pv.position))); color: "white"; font.features: { "tnum": 1 }; elide: Text.ElideNone }
        }
        Row {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: Math.round(16 * Theme.pt)
            spacing: 6
            PlayerButton { kind: "back"; anchors.verticalCenter: parent.verticalCenter; tip: "Back 10 seconds  (←)"; onClicked: pv.seekBy(-10) }
            PlayerButton { kind: mp.paused ? "play" : "pause"; big: true; anchors.verticalCenter: parent.verticalCenter; tip: mp.paused ? "Play  (Space)" : "Pause  (Space)"; onClicked: pv.togglePause() }
            PlayerButton { kind: "forward"; anchors.verticalCenter: parent.verticalCenter; tip: "On 10 seconds  (→)"; onClicked: pv.seekBy(10) }
            PlayerButton { visible: pv.info !== null && !!pv.info.next_episode; kind: "next"; anchors.verticalCenter: parent.verticalCenter; tip: "Next episode  (N)"; onClicked: pv.playNext() }
            Item { width: 10; height: 1 }
            PlayerButton { kind: mp.muted || mp.volume === 0 ? "muted" : "volume"; anchors.verticalCenter: parent.verticalCenter; tip: mp.muted ? "Sound on  (M)" : "Mute  (M)"; onClicked: mp.setProp("mute", mp.muted ? "no" : "yes") }
            GSlider {
                // The arrow keys seek ±10 s (Keys below): a focused slider
                // took them for itself (a nudge of its own).
                focusPolicy: Qt.NoFocus
                width: 100
                anchors.verticalCenter: parent.verticalCenter
                from: 0; to: 100
                value: mp.volume
                tip: "Volume  (↑ ↓)"
                onMoved: { mp.setProp("volume", String(Math.round(value))); pv.poke() }
            }
        }
        Row {
            anchors.right: parent.right
            anchors.rightMargin: 16
            anchors.bottom: parent.bottom
            anchors.bottomMargin: Math.round(16 * Theme.pt)
            spacing: 6
            PlayerButton {
                id: subButton
                kind: "subtitles"
                on: mp.sid > 0
                tip: "Audio & subtitles: languages, timing, sync, find more"
                onClicked: subPanel.visible = !subPanel.visible
            }
            PlayerButton {
                id: audioButton
                visible: pv.audioTracks.length > 1
                kind: "audio"
                tip: "Audio  (A)"
                onClicked: subPanel.visible = !subPanel.visible
            }
            PlayerButton {
                kind: "info"
                on: infoPanel.visible
                tip: "File and codec info  (I)"
                onClicked: infoPanel.visible = !infoPanel.visible
            }
            PlayerButton {
                kind: "crop"
                on: pv.autoCrop
                tip: pv.cropped ? "Cropped: click to show the whole picture  (C)" : "Auto Crop: trim the black bars now  (C)"
                onClicked: pv.toggleAutoCrop()
            }
            PlayerButton {
                id: motionButton
                kind: "motion"
                on: pv.effectiveMotion !== "off"
                tip: pv.effectiveMotion === "framegen" ? "Motion: Frame generation (RIFE)"
                   : pv.effectiveMotion === "smooth" ? "Motion: Smooth motion"
                   : "Motion: Off"
                onClicked: motionMenu.openAt(motionButton, motionButton.width - motionMenu.implicitWidth, -motionMenu.implicitHeight - 6)
            }
            PlayerButton {
                kind: pv.Window.window && pv.Window.window.visibility === Window.FullScreen ? "restore" : "fullscreen"
                tip: "Full screen  (F)"
                onClicked: pv.toggleFullScreen()
            }
        }
    }

    // ---- track menus ----
    function trackLabel(t) {
        const parts = [t.title, t.lang ? t.lang.toUpperCase() : ""].filter(x => x)
        let s = parts.length ? parts.join(" · ") : (t.type === "sub" ? "Subtitles " : "Track ") + t.id
        if (t.forced) s += " (forced)"
        if (t.external) s += " · saved"
        if (t.type === "audio" && t["demux-channel-count"]) s += " · " + t["demux-channel-count"] + " ch"
        return s
    }
    function trackMenu(type) {
        const list = type === "sub" ? subTracks : audioTracks
        const cur = type === "sub" ? mp.sid : mp.aid
        const items = []
        if (type === "sub") items.push({ id: "sub:no", text: "Off", checkable: true, checked: cur <= 0 })
        for (const t of list) items.push({ id: type + ":" + t.id, text: trackLabel(t), checkable: true, checked: t.id === cur })
        return [{ title: type === "sub" ? "Subtitles" : "Audio", items: items }]
    }
    function cycle(type) {
        const list = type === "sub" ? subTracks : audioTracks
        if (!list.length) return
        const cur = type === "sub" ? mp.sid : mp.aid
        const i = list.findIndex(t => t.id === cur)
        if (type === "sub" && i === list.length - 1) { mp.setProp("sid", "no"); toast.show("Subtitles off"); return }
        const t = list[(i + 1) % list.length]
        mp.setProp(type === "sub" ? "sid" : "aid", String(t.id))
        toast.show((type === "sub" ? "Subtitles: " : "Audio: ") + trackLabel(t))
    }
    AppMenu {
        id: subMenu
        flat: true
        dark: true
        accent: Theme.accent
        popupType: Popup.Item
        onTriggered: id => mp.setProp("sid", id.split(":")[1])
    }
    AppMenu {
        id: audioMenu
        flat: true
        dark: true
        accent: Theme.accent
        popupType: Popup.Item
        onTriggered: id => mp.setProp("aid", id.split(":")[1])
    }
    AppMenu {
        id: motionMenu
        flat: true
        dark: true
        accent: Theme.accent
        popupType: Popup.Item
        model: {
            const items = [
                { id: "off", text: "Off (original frame rate)", checkable: true, checked: pv.effectiveMotion === "off" },
                { id: "smooth", text: "Smooth motion", checkable: true, checked: pv.effectiveMotion === "smooth" }
            ]
            if (pv.framegenAvailable)
                items.push({ id: "framegen", text: "Frame generation (RIFE)", checkable: true, checked: pv.effectiveMotion === "framegen" })
            return [{ title: "Motion", items: items }]
        }
        onTriggered: id => pv.setMotion(id)
    }

    // ---- audio & subtitles ----
    // ---- (i): what's playing, how it gets here and how mpv shows it ----
    Rectangle {
        id: infoPanel
        visible: false
        z: 20
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.rightMargin: 16
        anchors.topMargin: Math.round(60 * Theme.pt)
        width: Math.round(440 * Theme.pt)
        height: infoCol.implicitHeight + 28
        radius: 12
        color: Qt.rgba(0.06, 0.06, 0.08, 0.92)
        border.width: 1
        border.color: Qt.rgba(1, 1, 1, 0.1)
        readonly property var m: { try { return JSON.parse(mp.info || "{}") || {} } catch (e) { return {} } }
        function fps(v) { return v > 0 ? (Math.round(v * 1000) / 1000) + " fps" : "" }
        function rate(b) { return b > 0 ? (b >= 1e6 ? (b / 1e6).toFixed(1) + " Mbit/s" : Math.round(b / 1000) + " kbit/s") : "" }
        function join(a) { return a.filter(x => x !== undefined && x !== null && x !== "").join("  ·  ") }
        readonly property var rows: {
            const m = infoPanel.m, i = pv.info || {}, vp = m.video_params || {}, ap = m.audio_params || {}
            const how = ({ direct: "Direct (the file as it is)", remux: "Repackaged", transcode: "Converted" })[i.method] || i.method || ""
            return [
                ["Playing", i.method === "direct" ? how : infoPanel.join([how, i.reason || ""])],
                ["Picture", infoPanel.join([m.hwdec_current && m.hwdec_current !== "no" ? "GPU decoding (" + m.hwdec_current + ")" : "CPU decoding", m.current_vo || ""])],
                ["File", infoPanel.join([m.file_format || "", m.file_size > 0 ? App.size(m.file_size) : "", pv.total > 0 ? App.clock(pv.total) : ""])],
                ["Video", infoPanel.join([m.video_format || m.video_codec || "", vp.w ? vp.w + "×" + vp.h : "", vp.pixelformat || "", vp["hw-pixelformat"] ? "(" + vp["hw-pixelformat"] + ")" : ""])],
                ["Colour", infoPanel.join([vp.colormatrix || "", vp.primaries || "", vp.gamma || "", vp["sig-peak"] > 1 ? "peak " + Math.round(vp["sig-peak"] * 203) + " nits" : ""])],
                ["Frames", infoPanel.join([
                    infoPanel.fps(m.container_fps),
                    m.estimated_vf_fps > 0 ? "shown at " + infoPanel.fps(m.estimated_vf_fps) : "",
                    pv.effectiveMotion === "framegen" ? "Frame gen (RIFE)" : pv.effectiveMotion === "smooth" ? "Smooth motion" : "",
                    infoPanel.rate(m.video_bitrate)
                ])],
                ["Audio", infoPanel.join([m.audio_codec_name || m.audio_codec || "", ap["hr-channels"] || ap.channels || "", ap.samplerate ? (ap.samplerate / 1000) + " kHz" : "", ap.format || "", infoPanel.rate(m.audio_bitrate)])],
                ["Buffer", m.demuxer_cache_duration > 0 ? Math.round(m.demuxer_cache_duration) + " s ahead" : ""]
            ].filter(r => r[1] !== "")
        }
        Column {
            id: infoCol
            x: 14; y: 14
            width: parent.width - 28
            spacing: 6
            GLabel { text: "Playing now"; color: "white"; font.bold: true }
            Repeater {
                model: infoPanel.rows
                delegate: Row {
                    required property var modelData
                    width: infoCol.width
                    spacing: 10
                    GLabel { width: Math.round(64 * Theme.pt); text: modelData[0]; color: Qt.rgba(1, 1, 1, 0.55); font.pixelSize: Theme.small }
                    GLabel { width: parent.width - Math.round(64 * Theme.pt) - 10; text: modelData[1]; color: "white"; font.pixelSize: Theme.small; wrapMode: Text.Wrap; elide: Text.ElideNone }
                }
            }
        }
    }
    SubtitlePanel {
        id: subPanel
        visible: false
        anchors.right: parent.right
        anchors.rightMargin: 16
        anchors.top: parent.top
        anchors.topMargin: 70
        anchors.bottom: parent.bottom
        anchors.bottomMargin: bottom.height
        player: mp
        info: pv.info
        tracks: pv.tracks
        onCloseRequested: visible = false
        onVisibleChanged: pv.poke()
    }

    // ---- Up Next ----
    Rectangle {
        id: upNext
        visible: false
        property int secs: 10
        function start() { secs = 10; visible = true; countdown.start() }
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: 40
        width: 320
        height: col.implicitHeight + 32
        radius: Theme.glassRadius
        color: Qt.rgba(0.1, 0.1, 0.11, 0.92)
        Timer {
            id: countdown
            interval: 1000
            repeat: true
            onTriggered: { if (--upNext.secs <= 0) { stop(); upNext.visible = false; pv.ending = false; pv.playNext() } }
        }
        Column {
            id: col
            x: 16; y: 16
            width: parent.width - 32
            spacing: 10
            GLabel { text: "Up next in " + upNext.secs + " s"; color: "white"; font.bold: true; font.pixelSize: Theme.title }
            Row {
                spacing: 10
                PushButton { primary: true; text: "Play Now"; onClicked: { countdown.stop(); upNext.visible = false; pv.ending = false; pv.playNext() } }
                PushButton { text: "Stop"; tip: "Back to the library"; onClicked: { countdown.stop(); upNext.visible = false; pv.stop() } }
            }
        }
    }

    Toast {
        id: toast
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        anchors.topMargin: 80
    }

    // ---- keyboard ----
    focus: active
    // Opening the player takes the keyboard from whatever had it (a list
    // or field of the page underneath), so the keys below work at once.
    onActiveChanged: if (active) forceActiveFocus()
    Keys.onPressed: e => {
        if (!pv.active) return
        const k = e.key
        const mods = e.modifiers || 0
        const shift = Math.floor(mods / 33554432) % 2 === 1
        const noCtrlAlt = Math.floor(mods / 67108864) === 0
        const isLeft = k === Qt.Key_Left || k === 16777234
        const isRight = k === Qt.Key_Right || k === 16777236
        const isUp = k === Qt.Key_Up || k === 16777235
        const isDown = k === Qt.Key_Down || k === 16777237
        const isJ = k === Qt.Key_J || k === 74
        const isL = k === Qt.Key_L || k === 76
        const isK = k === Qt.Key_K || k === 75
        const isM = k === Qt.Key_M || k === 77
        const isF = k === Qt.Key_F || k === 70
        const isC = k === Qt.Key_C || k === 67
        const isI = k === Qt.Key_I || k === 73
        const isS = k === Qt.Key_S || k === 83
        const isA = k === Qt.Key_A || k === 65
        const isN = k === Qt.Key_N || k === 78
        const isBrLeft = k === Qt.Key_BracketLeft || k === 91
        const isBrRight = k === Qt.Key_BracketRight || k === 93
        // A held key repeats: only seeking and volume should (Space held a
        // moment too long played, then paused again).
        if (e.isAutoRepeat && !(isLeft || isRight || isUp || isDown || isJ || isL || isBrLeft || isBrRight)) { e.accepted = true; return }
        let done = true
        if (k === Qt.Key_Space || isK) togglePause()
        else if (isLeft || isJ) seekBy(shift ? -30 : -10)
        else if (isRight || isL) seekBy(shift ? 30 : 10)
        else if (noCtrlAlt && !shift && k >= 48 && k <= 57) {
            if (pv.total > 0) seekTo(pv.total * (k - 48) / 10)
        }
        else if (isUp) { mp.setProp("volume", String(Math.min(130, mp.volume + 5))); toast.show("Volume " + Math.round(Math.min(130, mp.volume + 5)) + "%") }
        else if (isDown) { mp.setProp("volume", String(Math.max(0, mp.volume - 5))); toast.show("Volume " + Math.round(Math.max(0, mp.volume - 5)) + "%") }
        else if (isM) mp.setProp("mute", mp.muted ? "no" : "yes")
        else if (isF) toggleFullScreen()
        else if (isC) toggleAutoCrop()
        else if (isI) infoPanel.visible = !infoPanel.visible
        else if (isS) cycle("sub")
        else if (isBrLeft || isBrRight) {
            const s = subPanel.setScale(subPanel.subScale + (isBrRight ? 1 : -1) * (subPanel.subScale > 0.5 || (isBrRight && subPanel.subScale >= 0.5) ? 0.1 : 0.05))
            toast.show("Subtitle size " + Math.round(s * 100) + "%")
        }
        else if (isA) cycle("audio")
        else if (isN) playNext()
        else if (k === Qt.Key_Escape) {
            if (upNext.visible) { countdown.stop(); upNext.visible = false }
            const w = pv.Window.window
            if (w && w.visibility === Window.FullScreen) w.showNormal(); else stop()
        } else done = false
        if (done) { e.accepted = true; poke() }
    }
}
