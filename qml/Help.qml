pragma Singleton
import QtQuick

// Every action with its shortcut (for menus, tooltips and the Shortcuts
// page) and the help topics (the searchable Help window).
QtObject {
    readonly property var shortcuts: [
        { id: "home", group: "Browsing", action: "Home", keys: ["Ctrl+1"] },
        { id: "discover", group: "Browsing", action: "Discover (add or stream anything)", keys: ["Ctrl+2"] },
        { id: "movies", group: "Browsing", action: "Movies", keys: ["Ctrl+3"] },
        { id: "shows", group: "Browsing", action: "Shows", keys: ["Ctrl+4"] },
        { id: "sports", group: "Browsing", action: "Sports", keys: ["Ctrl+5"] },
        { id: "search", group: "Browsing", action: "Search the library", keys: ["Ctrl+F"] },
        { id: "back", group: "Browsing", action: "Back", keys: ["Alt+Left"] },
        { id: "refresh", group: "Browsing", action: "Load again", keys: ["F5"] },

        { id: "pause", group: "Playing", action: "Play or pause", keys: ["Space", "K"] },
        { id: "seek", group: "Playing", action: "Back / on 10 seconds", keys: ["Left", "Right", "J", "L"] },
        { id: "volume", group: "Playing", action: "Volume up / down", keys: ["Up", "Down"] },
        { id: "mute", group: "Playing", action: "Mute", keys: ["M"] },
        { id: "fullscreen", group: "Playing", action: "Full screen", keys: ["F"] },
        { id: "autocrop", group: "Playing", action: "Auto Crop (trim black bars)", keys: ["C"] },
        { id: "subs", group: "Playing", action: "Next subtitles (or off)", keys: ["S"] },
        { id: "subsize", group: "Playing", action: "Subtitles smaller / bigger", keys: ["[", "]"] },
        { id: "audio", group: "Playing", action: "Next audio track", keys: ["A"] },
        { id: "next", group: "Playing", action: "Next episode", keys: ["N"] },
        { id: "stopplay", group: "Playing", action: "Leave full screen, then stop", keys: ["Esc"] },

        { id: "settings", group: "Matinee", action: "Settings", keys: ["Ctrl+,"] },
        { id: "sidebar", group: "Matinee", action: "Show or hide the sidebar", keys: ["Ctrl+Alt+S"] },
        { id: "fullscreenwin", group: "Matinee", action: "Full screen window", keys: ["Ctrl+Shift+F"] },
        { id: "close", group: "Matinee", action: "Close the window", keys: ["Ctrl+W"] },
        { id: "quit", group: "Matinee", action: "Quit", keys: ["Ctrl+Q"] },
        { id: "help", group: "Help", action: "Matinee Help", keys: ["F1"] },
        { id: "shortcutlist", group: "Help", action: "Keyboard shortcuts", keys: ["Ctrl+/"] }
    ]

    function entry(id) {
        for (const s of shortcuts) if (s.id === id) return s
        return null
    }
    function key(id) {
        const e = entry(id)
        return e && e.keys.length ? e.keys[0] : ""
    }
    function tip(text, id) {
        const k = key(id)
        return k ? text + "  (" + k + ")" : text
    }

    readonly property var topics: [
        { title: "Signing in", body: "Matinee for the desktop talks to your Matinee server. The first time, give its address (the same one you open in the browser, like http://server:8797), your user name and password. The sign-in is kept in the keyring, so you stay signed in.\nTo sign in as someone else, use Matinee > Sign Out." },
        { title: "Finding something to watch", body: "Home has what you're in the middle of, what's next in the shows you watch, and what's new.\nMovies, Shows and Sports list everything in the library: sort by name, date added, year or rating, and turn on On the Drive Only to see just what plays straight away.\nType in the search field at the top to find a title by name." },
        { title: "Adding new shows and movies", body: "Open Discover (Ctrl+2): trending, popular, coming soon and top rated, whether you have them or not. Type in the search field at the top to find any movie or show.\nHover over a poster and click ＋ Add: Matinee watches for it and downloads it (new episodes of shows too). Or click ▶ Stream to watch it now without downloading: pick a release and it plays (Premiumize fetches it first if it doesn't have it yet; nothing is saved on the drive).\nClick a poster to open its page with the same choices." },
        { title: "Playing", body: "Click a poster to see the title; click Play (or Resume) to watch. Shows play the next episode you haven't seen; pick any episode in the list below.\nMatinee plays the file straight from the server, whatever its format, and remembers where you stopped, on every device." },
        { title: "Subtitles and audio", body: "In the player, the speech bubble opens Audio & Subtitles: pick the audio language and the subtitles (S and A go through them too).\nSize: A− and A+ (or [ and ]) shrink or grow them as far as you like, from 10%; Height moves them up the screen. Both are kept for every video.\nTiming: −/+ moves the subtitles earlier or later straight away. For subtitles saved next to the file, Save Timing writes it into the file for every device, and Auto Sync lines them up with the speech by itself.\nFind More searches the subtitle sites in a language you pick; click one to use it (for files on the drive it's saved next to the file)." },
        { title: "Auto Crop (black bars)", body: "Auto Crop trims the black bars of films made wider (or narrower) than the screen, so the picture fills it. Press C or click the crop button. Matinee remembers it for that title.\nTo have it on for everything, turn it on in Settings." },
        { title: "Motion (Smooth motion and Frame generation)", body: "Click the motion button in the player bar (or open Settings) to choose how frame rates are played.\nSmooth motion uses the GPU to blend neighbouring frames so 24 fps films play without judder on 60/120 Hz screens.\nFrame generation uses RIFE on the GPU to synthesize new frames up to 60 fps (4K video is scaled to 1080p for real-time speed)." },
        { title: "Up Next", body: "When an episode ends, the next one starts after 10 seconds. Play Now starts it straight away; Stop goes back to the library.\nN skips to the next episode at any time." }
    ]
}
