import QtQuick

// Scrolling with momentum for a Flickable whose own dragging is off.
// Call wheel(event) from a WheelHandler attached to the Flickable itself.
//  - Touchpad / smooth scroll (small pixel deltas): content follows fingers 1:1;
//    release speed is a smoothed average of the last moves, then glides with
//    content-scaled deceleration.
//  - Mouse wheel (larger discrete steps or angle-only deltas): each notch eases
//    smoothly over ~0.14-0.20s; successive notches extend the destination with
//    velocity continuity, and reversals immediately stop and reverse direction.
QtObject {
    id: k
    property Flickable target
    property bool horizontal: false
    // Pixels one wheel notch moves (the view's row or cell size).
    property real notch: 60
    property bool enabled: Theme.reduceMotion !== true

    property real velocity: 0          // px/s, positive = towards the end
    property real maximumVelocity: 7000
    property real deceleration: 2400   // base px/s² (scaled by scrollable range)
    property bool wheelAnimating: false
    property real wheelTarget: 0
    property real wheelStart: 0
    property real wheelStartVelocity: 0
    property real wheelElapsed: 0
    property real wheelDuration: 0.18
    property double lastPixelTime: 0
    property real pixelVelocity: 0
    property bool touchpadStream: false

    function pos() { return horizontal ? target.contentX : target.contentY }
    function minPos() { return horizontal ? target.originX : target.originY }
    function maxPos() {
        return horizontal ? target.originX + Math.max(0, target.contentWidth - target.width)
                          : target.originY + Math.max(0, target.contentHeight - target.height)
    }
    // Scale glide distance gracefully with scrollable content height/width:
    // short lists settle crisply, long lists glide further.
    function contentScale() {
        const span = Math.max(1, maxPos() - minPos())
        return Math.max(0.7, Math.min(1.5, Math.sqrt(span / 2400)))
    }
    function moveTo(p) {
        const c = Math.max(minPos(), Math.min(maxPos(), p))
        if (horizontal) target.contentX = c; else target.contentY = c
    }
    function stop() {
        velocity = 0; wheelAnimating = false; anim.stop(); release.stop()
        lastPixelTime = 0; pixelVelocity = 0; touchpadStream = false
    }

    property int debugLeft: Theme.wheelDebug ? 40 : 0
    function wheel(e) {
        if (!target) return
        if (debugLeft > 0) {
            debugLeft--
            console.warn("matinee wheel: device", e.device ? e.device.name : "?", "type", e.device ? e.device.type : -1,
                         "angle", e.angleDelta.x, e.angleDelta.y, "pixel", e.pixelDelta.x, e.pixelDelta.y,
                         "phase", e.phase, "end", e.isEndEvent === true)
        }
        const ang = horizontal ? e.angleDelta.x : e.angleDelta.y
        const pix = horizontal ? e.pixelDelta.x : e.pixelDelta.y
        const now = Date.now()
        const dt = lastPixelTime > 0 ? (now - lastPixelTime) / 1000 : 0
        const isDeviceTouchpad = !!(e.device && e.device.type === PointerDevice.TouchPad)
        const touchpad = isDeviceTouchpad || pix !== 0
        if (touchpad) {
            touchpadStream = true
            if (pix === 0 && ang === 0) {
                if (e.isEndEvent === true || e.phase === Qt.ScrollEnd) { release.stop(); finishPixels() }
                return
            }
            applyPixels(pix !== 0 ? pix : ang / 8, e.phase !== Qt.ScrollMomentum)
            if (e.isEndEvent === true || e.phase === Qt.ScrollEnd) { release.stop(); finishPixels() }
            return
        }
        touchpadStream = false
        const rawSteps = (ang !== 0 ? ang : pix * 8) / 120
        const steps = Math.max(-5, Math.min(5, rawSteps))
        if (steps !== 0) start(steps)
    }

    function applyPixels(px, synthesize) {
        if (maxPos() <= minPos()) return
        const now = Date.now()
        const delta = -px
        const dt = lastPixelTime > 0 ? (now - lastPixelTime) / 1000 : 0
        anim.stop(); wheelAnimating = false; velocity = 0
        moveTo(pos() + delta)
        if (!synthesize || !enabled) { release.stop(); lastPixelTime = 0; pixelVelocity = 0; return }
        if (dt >= 0.004 && dt <= 0.08) {
            const inst = delta / dt
            pixelVelocity = pixelVelocity === 0 ? inst : pixelVelocity * 0.65 + inst * 0.35
        } else {
            pixelVelocity = delta * 18
        }
        const maxV = maximumVelocity * Math.min(1.25, contentScale())
        pixelVelocity = Math.max(-maxV, Math.min(maxV, pixelVelocity))
        lastPixelTime = now
        release.restart()
    }
    function finishPixels() {
        lastPixelTime = 0
        touchpadStream = false
        velocity = pixelVelocity
        pixelVelocity = 0
        if (Math.abs(velocity) < 40) { stop(); return }
        anim.start()
    }

    function start(steps) {
        const scale = contentScale()
        const stepPx = notch * Math.max(1.0, Math.min(1.45, scale))
        const delta = -steps * stepPx
        const cur = pos()
        if (!enabled) { stop(); moveTo(cur + delta); return }
        const pending = wheelAnimating ? wheelTarget - cur : 0
        const sameDir = pending * delta > 0
        const origin = sameDir ? wheelTarget : cur
        wheelTarget = Math.max(minPos(), Math.min(maxPos(), origin + delta))
        release.stop(); lastPixelTime = 0; pixelVelocity = 0
        if (Math.abs(wheelTarget - cur) < 0.5) { stop(); return }
        const dist = Math.abs(wheelTarget - cur)
        wheelDuration = Math.max(6, Math.min(12, 13 - dist / 90)) / 60
        wheelStartVelocity = (wheelAnimating && velocity * (wheelTarget - cur) > 0) ? velocity : 0
        wheelStart = cur
        wheelElapsed = 0
        wheelAnimating = true
        anim.start()
    }
    // From the start position and speed to the destination at rest.
    function curve(t) {
        const span = wheelTarget - wheelStart
        const v0 = wheelStartVelocity * wheelDuration
        const t2 = t * t, t3 = t2 * t
        return { position: wheelStart + v0 * (t3 - 2 * t2 + t) + span * (3 * t2 - 2 * t3),
                 velocity: (v0 * (3 * t2 - 4 * t + 1) + span * (6 * t - 6 * t2)) / wheelDuration }
    }
    function advance(frameTime) {
        if (!target) { stop(); return }
        if (wheelAnimating) {
            wheelElapsed += Math.max(0, Math.min(0.05, frameTime))
            const t = Math.min(1, wheelElapsed / wheelDuration)
            const c = curve(t)
            moveTo(c.position)
            velocity = t === 1 ? 0 : c.velocity
            if (t === 1 || (velocity < 0 && pos() <= minPos()) || (velocity > 0 && pos() >= maxPos())) stop()
            return
        }
        const dt = Math.min(0.05, frameTime)
        if (dt <= 0) return
        const next = Math.max(minPos(), Math.min(maxPos(), pos() + velocity * dt))
        const hit = next === pos() && ((velocity < 0 && next <= minPos()) || (velocity > 0 && next >= maxPos()))
        moveTo(next)
        const effDecel = deceleration / contentScale()
        const speed = Math.max(0, Math.abs(velocity) - effDecel * dt)
        velocity = Math.sign(velocity) * speed
        if (hit || speed < 1) stop()
    }

    // Fingers lifted without an end event (the events just stop): glide.
    property Timer release: Timer { interval: 45; onTriggered: k.finishPixels() }
    // In step with the frames (a plain timer stutters against vsync).
    property FrameAnimation anim: FrameAnimation { onTriggered: k.advance(frameTime) }
}
