pragma Singleton
import QtQuick

// What every view needs: the controller (set by Main.qml) and small helpers.
QtObject {
    property var m: null
    // The signed-in profile's role: owner, adult, kid or guest.
    property string role: ""
    // Main.qml sets this to its toast.
    property var toaster: null
    function toast(msg, isError) { if (toaster) toaster(msg, isError === true) }
    // Main.qml sets this: opens the TMDB/OMDb key guide (service, done(settings)).
    property var keyGuider: null
    function keyGuide(service, done) { if (keyGuider) keyGuider(service, done) }
    function size(b) {
        b = Number(b || 0)
        if (b >= 1e12) return (b / 1e12).toFixed(1) + " TB"
        if (b >= 1e9) return (b / 1e9).toFixed(1) + " GB"
        if (b >= 1e6) return Math.round(b / 1e6) + " MB"
        return Math.round(b / 1e3) + " KB"
    }
    function img(src, w) { return src && m ? m.img(src, w) : "" }
    // 0:42, 1:02:05
    function clock(s) {
        s = Math.max(0, Math.floor(s || 0))
        const h = Math.floor(s / 3600), mi = Math.floor(s / 60) % 60, se = s % 60
        const two = n => (n < 10 ? "0" : "") + n
        return h > 0 ? h + ":" + two(mi) + ":" + two(se) : mi + ":" + two(se)
    }
    // "1 h 52 min", "48 min"
    function duration(min) {
        min = Math.round(min || 0)
        if (min <= 0) return ""
        return min >= 60 ? Math.floor(min / 60) + " h " + (min % 60 ? (min % 60) + " min" : "") : min + " min"
    }
    function episodeCode(s, e) { return "S" + (s < 10 ? "0" : "") + s + "E" + (e < 10 ? "0" : "") + e }
}
