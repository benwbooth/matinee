pragma Singleton
import QtQuick

// Colours, type and sizes: macOS 26 ("Tahoe") Finder, matched to hearth's
// Look spec (hearth README): 1 pt = 1.125 logical px, SF Pro or Inter at
// 13 pt, 12 pt glass corners, accent selection. Follows hearth's light/dark
// mode and accent when its settings exist, else Matinee's own setting.
QtObject {
    id: t

    // Set by Main.qml from Matinee's settings and hearth's appearance.
    property string mode: "auto"          // auto, dark, light
    property var hearth: ({})
    // MATINEE_WHEEL_DEBUG=1 logs wheel events (Main.qml sets it).
    property bool wheelDebug: false
    // hearth's Reduce motion: no gliding or extra animation.
    readonly property bool reduceMotion: (hearth || {}).reduceMotion === true
    // Toolbar glyph: the "-symbolic" form of each name first (one-colour
    // glyphs as in Finder's toolbar), then the names as given.
    function glyph(name) {
        if (!name) return ""
        const ns = name.split("|")
        return ns.map(n => n.endsWith("-symbolic") ? n : n + "-symbolic").concat(ns).join("|")
    }
    function iconUrl(name, tint) {
        if (!name) return ""
        const t = tint !== undefined && tint.a > 0 ? "&tint=" + tint.toString().replace("#", "") : ""
        return "image://icon/" + name + "?r=" + (dark ? "d" : "l") + t
    }
    readonly property bool hearthDark: {
        const m = (hearth || {}).mode || "dark"
        if (m === "light") return false
        if (m === "auto") { const h = new Date().getHours(); return h < 7 || h >= 19 }
        return true
    }
    // Matinee is always dark: a cinema look of its own (near-black, dark red
    // highlights, blue for progress and focus), whatever the desktop's mode.
    readonly property bool dark: true

    readonly property real pt: 1.125

    // --- colours ---
    readonly property color accent: "#c0172f"          // dark red: primary actions, the place you're in
    readonly property color accentBright: "#e0243f"
    readonly property color blue: "#3a7bff"            // progress, focus, secondary highlights
    readonly property color accentText: "#ffffff"
    readonly property color window: "#0b0b0f"
    readonly property color content: "#0b0b0f"
    readonly property color sidebar: "#101016"
    readonly property color toolbar: "#0d0d12"
    readonly property color card: "#15151c"
    readonly property color glass: Qt.rgba(0.085, 0.085, 0.11, 0.96)
    readonly property color glassMenu: Qt.rgba(0.075, 0.075, 0.10, 0.995)
    readonly property color glassRim: Qt.rgba(1, 1, 1, 0.10)
    readonly property color glassEdge: Qt.rgba(0, 0, 0, 0.7)
    readonly property color fg: "#f3f3f6"
    readonly property color fgSecondary: Qt.rgba(1, 1, 1, 0.58)
    readonly property color fgTertiary: Qt.rgba(1, 1, 1, 0.34)
    readonly property color fgDisabled: Qt.rgba(1, 1, 1, 0.28)
    readonly property color separator: Qt.rgba(1, 1, 1, 0.07)
    readonly property color hover: Qt.rgba(1, 1, 1, 0.06)
    readonly property color pressed: Qt.rgba(1, 1, 1, 0.12)
    readonly property color selectedInactive: Qt.rgba(0.75, 0.09, 0.18, 0.22)
    readonly property color rowAlt: Qt.rgba(1, 1, 1, 0.03)
    readonly property color field: Qt.rgba(1, 1, 1, 0.07)
    readonly property color danger: "#ff4d5e"
    readonly property color good: "#2fbf71"
    readonly property color shadow: Qt.rgba(0, 0, 0, 0.6)
    readonly property color dropTarget: Qt.rgba(accent.r, accent.g, accent.b, 0.25)

    // --- type ---
    readonly property var families: Qt.fontFamilies()
    function has(f) { return families.indexOf(f) >= 0 }
    readonly property string family: has("SF Pro") ? "SF Pro" : has("SF Pro Text") ? "SF Pro Text"
        : has("Inter") ? "Inter" : has("Inter Variable") ? "Inter Variable" : has("Noto Sans") ? "Noto Sans" : "sans-serif"
    // Inter is ~4% larger than SF at the same size.
    readonly property real fontScale: family.indexOf("Inter") === 0 ? 0.962 : 1.0
    readonly property real body: Math.round(13 * pt * fontScale * 10) / 10       // 13 pt
    readonly property real small: Math.round(11 * pt * fontScale * 10) / 10      // 11 pt
    readonly property real caption: Math.round(10 * pt * fontScale * 10) / 10
    readonly property real title: Math.round(15 * pt * fontScale * 10) / 10
    readonly property real large: Math.round(20 * pt * fontScale * 10) / 10
    readonly property string mono: has("JetBrains Mono") ? "JetBrains Mono" : has("SF Mono") ? "SF Mono" : "monospace"

    // --- metrics ---
    readonly property int toolbarHeight: Math.round(52 * pt)
    readonly property int controlHeight: Math.round(28 * pt)
    readonly property int rowHeight: Math.round(24 * pt)
    readonly property int sidebarRow: Math.round(26 * pt)
    readonly property int radius: Math.round(6 * pt)
    readonly property int glassRadius: Math.round(12 * pt)
    readonly property int windowRadius: Math.round(16 * pt)
    readonly property int menuRow: Math.round(24 * pt)
    readonly property int menuPad: Math.round(5 * pt)
    readonly property int spacing: 8
    readonly property int tooltipDelay: 800

    // --- motion ---
    readonly property int fast: 120
    readonly property int normal: 180
}
