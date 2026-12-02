pragma Singleton
import QtQuick

// Server calls that run in the background and answer later:
//   Async.get(m, "/api/library/home", r => ...)          // r = data
//   Async.send(m, "POST", "/api/play", body, r => ..., e => ...)
// `done` gets the reply's data; `failed` (optional) gets the error text,
// else the error goes to the window's toast through `onError`.
QtObject {
    property int seq: 0
    property var waiting: ({})
    property var hooked: []
    // Set by Main.qml: shows errors nobody handled.
    property var onError: null

    function call(controller, start, done) {
        if (!controller) return
        if (hooked.indexOf(controller) < 0) {
            hooked.push(controller)
            controller.asyncReply.connect(reply)
        }
        const k = "a" + (++seq)
        if (done) waiting[k] = done
        start(k)
        return k
    }
    function reply(k, json) {
        const done = waiting[k]
        if (!done) { console.warn("matinee async: reply nobody waited for", k); return }
        delete waiting[k]
        let v = null
        try { v = JSON.parse(json) } catch (e) { v = { ok: false, error: String(json) } }
        done(v)
    }
    function send(m, method, path, body, done, failed) {
        return call(m, k => m.request(k, method, path, body === undefined || body === null ? "" : JSON.stringify(body)), r => {
            if (r.ok) { if (done) done(r.data) }
            else if (failed) failed(r.error, r.status)
            else if (onError && r.status !== 401) onError(r.error)
        })
    }
    function get(m, path, done, failed) { return send(m, "GET", path, null, done, failed) }
    // qBittorrent actions (form posts through the server's /api/qbit).
    function form(m, path, fields, done, failed) {
        return call(m, k => m.postForm(k, path, JSON.stringify(fields)), r => {
            if (r.ok) { if (done) done(r.data) }
            else if (failed) failed(r.error, r.status)
            else if (onError && r.status !== 401) onError(r.error)
        })
    }
}
