import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window
import QtCore as QC
import Qt.labs.platform as Platform
import GlobalMenu
import Matinee

// The Matinee window: places on the left (Home, Movies, Shows, Sports),
// posters in the middle, a title's page over them, and the player over
// everything while something plays.
ApplicationWindow {
    id: win

    // The window's size, and whether it was maximized, come back at the next
    // start (where it goes is arbor's: Wayland apps can't place themselves).
    QC.Settings {
        id: windowPlace
        category: "window"
        location: QC.StandardPaths.writableLocation(QC.StandardPaths.AppConfigLocation) + "/window.ini"
        property int width: 0
        property int height: 0
        property bool maximized: false
        property bool restored: false
        property bool maximizeWhenShown: false
        function note() {
            if (!restored) return
            if (win.visibility === Window.Maximized) maximized = true
            else if (win.visibility === Window.Windowed) { maximized = false; width = win.width; height = win.height }
        }
        Component.onCompleted: {
            if (width >= win.minimumWidth && height >= win.minimumHeight) { win.width = width; win.height = height }
            if (maximized) { if (win.visible) win.showMaximized(); else maximizeWhenShown = true }
            restored = true
        }
    }
    // Where you were (page, open title, sidebar, calendar view, search, what
    // was playing and where), so a restart or reboot comes back to it.
    QC.Settings {
        id: lastSession
        category: "session"
        location: QC.StandardPaths.writableLocation(QC.StandardPaths.AppConfigLocation) + "/session.ini"
        property string state: ""
    }
    property bool sessionRestored: false
    property bool quitting: false
    readonly property bool sessionInTests: m.env("MATINEE_TEST_RESTORE") === "1"
    function saveSession() {
        if ((testing && !sessionInTests) || quitting || !sessionRestored || !m.signedIn) return
        lastSession.state = JSON.stringify({
            page: page, titles: titleStack, sidebar: sidebarShown, calendar: calendarView.mode,
            search: search.text, playing: player.snapshot()
        })
        lastSession.sync()
    }
    function restoreSession() {
        if (sessionRestored) return
        sessionRestored = true
        if (testing && !sessionInTests) return
        let s = null
        try { s = JSON.parse(lastSession.state || "null") } catch (e) {}
        if (!s) return
        // The search text first: typing it jumps to Search on its own.
        if (s.search) search.text = s.search
        if (s.page) page = s.page
        if (Array.isArray(s.titles)) titleStack = s.titles.filter(t => typeof t === "number")
        if (s.sidebar !== undefined) sidebarShown = s.sidebar
        if (s.calendar) calendarView.mode = s.calendar
        if (s.playing && s.playing.request) {
            player.startPaused = true
            const at = s.playing.position > 0 ? Math.max(0, s.playing.position - 3) : s.playing.request.start
            player.play(at === undefined || at === null ? s.playing.request : Object.assign({}, s.playing.request, { start: at }))
        }
    }
    onPageChanged: saveSession()
    onTitleStackChanged: saveSession()
    onSidebarShownChanged: saveSession()
    Connections { target: calendarView; function onModeChanged() { win.saveSession() } }
    Connections { target: player; function onActiveChanged() { win.saveSession() } }
    Timer { interval: 10000; repeat: true; running: player.active && (!win.testing || win.sessionInTests); onTriggered: win.saveSession() }
    Connections {
        target: win
        function onWidthChanged() { windowPlace.note() }
        function onHeightChanged() { windowPlace.note() }
        function onVisibilityChanged() { windowPlace.note() }
        function onVisibleChanged() {
            if (win.visible && windowPlace.maximizeWhenShown) { windowPlace.maximizeWhenShown = false; win.showMaximized() }
        }
    }
    // The toolbar is the title bar (the shared window chrome, as in all of
    // Ben's apps).
    flags: Qt.Window | Qt.FramelessWindowHint
    visible: true
    width: 1280
    height: 820
    minimumWidth: 760
    minimumHeight: 520
    title: player.active && player.info ? player.info.title + " — Matinee" : "Matinee"
    color: player.active ? "black" : Theme.window

    Matinee { id: m }

    // ---- state ----
    readonly property var settings: JSON.parse(m.settingsJson || "{}")
    readonly property var me: JSON.parse(m.meJson || "{}")
    Binding { target: App; property: "role"; value: win.me.role || "" }
    property string page: "home"               // home, discover, movies, shows, sports, search
    property var titleStack: []                // title ids opened, newest last
    readonly property int openTitle: titleStack.length ? titleStack[titleStack.length - 1] : 0
    readonly property bool anySheet: signIn.visible || sourcesSheet.visible || settingsSheet.visible || helpWindow.visible || welcome.visible || aboutSheet.visible || keyGuide.visible

    function putSetting(k, v) { const s = Object.assign({}, settings); s[k] = v; m.saveSettings(JSON.stringify(s)) }
    function go(p) { page = p; titleStack = []; if (p === "search") Qt.callLater(() => search.forceActiveFocus()) }
    function openTitleId(id, stream) { titleView.autoStream = stream === true; titleStack = titleStack.concat([id]) }
    function openItem(item) {
        if (!item || !item.id) return
        titleStack = titleStack.concat([item.id])
    }
    function back() { if (titleStack.length) titleStack = titleStack.slice(0, -1) }
    function playItem(item) {
        if (item.locked) { toast.show("Ask a grown-up to let you watch this one."); return }
        play(item.episode_id ? { episode_id: item.episode_id, title_id: item.id } : { title_id: item.id })
    }
    function play(req) { player.play(req) }
    function reload() {
        if (page === "home") homeView.reload()
        else libraryView.reload()
        if (openTitle) titleView.load()
    }

    Binding { target: Theme; property: "mode"; value: win.settings.appearance || "auto" }
    Component.onCompleted: {
        App.m = m
        App.toaster = (msg, isError) => toast.show(msg, [], isError)
        App.keyGuider = (service, done) => keyGuide.openFor(service, done)
        Async.onError = e => toast.show(e, [], true)
        try { Theme.hearth = JSON.parse(m.env("MATINEE_HEARTH") || "{}") || {} } catch (e) {}
        m.setIconTheme(Theme.dark)
        m.start()
        // Nothing saved yet (first start): straight to signing in, once the
        // window is up (a popup opened before that never shows on Qt 6.12).
        firstSignIn.start()
        if (testing) testTimer.start()
    }
    Timer { id: firstSignIn; interval: 250; onTriggered: if (!m.starting && !m.signedIn && !signIn.visible) signIn.open() }
    Connections { target: Theme; function onDarkChanged() { m.setIconTheme(Theme.dark) } }
    Connections {
        target: m
        function onSignedInChanged() {
            if (m.signedIn) {
                signIn.close()
                homeView.reload()
                libraryView.reload()
                if (!win.settings.welcomed && !win.testing) welcome.open()
                win.restoreSession()
            } else if (!m.starting) {
                if (player.active) player.stop()
                signIn.open()
            }
        }
        function onStartingChanged() { if (!m.starting && !m.signedIn) signIn.open() }
        function onNotify(level, message) { toast.show(message, [], level === "error") }
    }
    Connections { target: Qt.application; function onAboutToQuit() { win.saveSession(); win.quitting = true; if (player.active) player.stop(false) } }
    // Closing the window keeps Matinee in the tray (its calendar of what's
    // coming); Quit (Ctrl+Q, the tray's menu) ends it. Without a tray it quits.
    onClosing: close => {
        saveSession()
        if (player.active) player.stop(false)
        if (tray.available && !testing && !quitting) {
            close.accepted = false
            win.hide()
            if (!trayHint.shown && tray.supportsMessages) {
                tray.showMessage("Matinee is still in the tray", "Click its icon to see what's coming up, or pick Quit Matinee from its menu to close it.", Platform.SystemTrayIcon.Information, 5000)
                trayHint.shown = true
            }
            return
        }
        quitting = true
        Qt.quit()
    }

    // ---- the tray: what's coming up, and the window back ----
    QC.Settings {
        id: trayHint
        category: "tray"
        location: QC.StandardPaths.writableLocation(QC.StandardPaths.AppConfigLocation) + "/window.ini"
        property bool shown: false
    }
    function showMain(page) {
        if (windowPlace.maximized) win.showMaximized(); else win.show()
        win.raise()
        win.requestActivate()
        if (page) go(page)
    }
    // Today's count for the tray's tooltip, every half hour.
    property var trayToday: []
    function loadTrayToday() {
        if (!m.signedIn) { trayToday = []; return }
        const d = new Date(), e = new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1)
        Async.get(m, "/api/calendar?start=" + trayCalendar.iso(d) + "&end=" + trayCalendar.iso(e), r => {
            const now = Date.now()
            win.trayToday = (r || []).filter(x => x.all_day || new Date(x.start).getTime() + 60000 * Math.max(30, x.runtime || 0) > now)
        }, () => {})
    }
    Timer { interval: 30 * 60000; repeat: true; running: m.signedIn && !win.testing; triggeredOnStart: true; onTriggered: win.loadTrayToday() }
    Platform.SystemTrayIcon {
        id: tray
        visible: !win.testing
        icon.name: "matinee"
        tooltip: !m.signedIn ? "Matinee: not signed in"
            : win.trayToday.length === 0 ? "Matinee: nothing more on today. Click to see what's coming up."
            : "Matinee: " + (win.trayToday.length === 1 ? "1 thing" : win.trayToday.length + " things") + " on today, next " + win.trayToday[0].title + ". Click to see what's coming up."
        onActivated: reason => {
            if (reason === Platform.SystemTrayIcon.Trigger) {
                if (trayCalendar.visible) trayCalendar.hide(); else trayCalendar.popup()
            } else if (reason === Platform.SystemTrayIcon.DoubleClick || reason === Platform.SystemTrayIcon.MiddleClick) {
                trayCalendar.hide()
                win.showMain("")
            }
        }
        menu: Platform.Menu {
            Platform.MenuItem { text: "Coming Up…"; onTriggered: trayCalendar.popup() }
            Platform.MenuItem { text: "Open Matinee"; onTriggered: win.showMain("") }
            Platform.MenuItem { text: "Calendar"; onTriggered: win.showMain("calendar") }
            Platform.MenuSeparator {}
            Platform.MenuItem { text: "Quit Matinee"; onTriggered: { win.quitting = true; Qt.quit() } }
        }
    }
    TrayCalendar {
        id: trayCalendar
        testing: win.testing
        onOpenTitle: id => { hide(); win.showMain(""); win.openTitleId(id, false) }
        onOpenMain: page => { hide(); win.showMain(page) }
    }

    // ---- menus (global menu bar + ☰) ----
    function mk(id, text, icon, enabled) { return { id: id, text: text, icon: icon, enabled: enabled !== false, shortcut: Help.key(id) } }
    readonly property var menuModel: [
        { title: "Matinee", items: [
            mk("about", "About Matinee", "help-about"),
            { separator: true },
            mk("settings", "Settings…", "preferences-system|configure"),
            mk("signout", "Sign Out", "system-log-out", m.signedIn),
            { separator: true },
            mk("quit", "Quit Matinee", "application-exit")
        ] },
        { title: "Go", items: [
            mk("home", "Home", "go-home"),
            mk("discover", "Discover", "compass|applications-internet"),
            mk("movies", "Movies", "video-x-generic"),
            mk("shows", "Shows", "video-television|video-x-generic"),
            mk("sports", "Sports", "applications-games|trophy"),
            { separator: true },
            mk("calendar", "Calendar", "view-calendar|office-calendar"),
            mk("history", "History", "document-open-recent"),
            mk("requests", "Requests", "mail-message|dialog-question"),
            Object.assign(mk("downloads", "Downloads", "folder-download|download"), { enabled: App.role === "owner" }),
            Object.assign(mk("server", "Server Settings", "preferences-system|configure"), { enabled: App.role === "owner" }),
            { separator: true },
            mk("search", "Search", "edit-find|system-search"),
            mk("back", "Back", "go-previous", titleStack.length > 0),
            mk("refresh", "Load Again", "view-refresh")
        ] },
        { title: "View", items: [
            Object.assign(mk("sidebar", "Sidebar", "sidebar-show|view-left-pane"), { checkable: true, checked: sidebarShown }),
            mk("fullscreenwin", "Full Screen", "view-fullscreen")
        ] },
        { title: "Help", items: [
            mk("help", "Matinee Help", "help-contents|help-about"),
            mk("shortcutlist", "Keyboard Shortcuts", "input-keyboard|preferences-desktop-keyboard"),
            mk("welcome", "Welcome Tour", "help-hint|help-about")
        ] }
    ]
    property bool sidebarShown: true
    function act(id) {
        switch (id) {
        case "about": aboutSheet.open(); break
        case "settings": settingsSheet.open(); break
        case "signout": m.signOut(); break
        case "quit": Qt.quit(); break
        case "home": go("home"); break
        case "discover": go("discover"); break
        case "movies": go("movies"); break
        case "shows": go("shows"); break
        case "sports": go("sports"); break
        case "calendar": go("calendar"); break
        case "history": go("history"); break
        case "requests": go("requests"); break
        case "downloads": if (App.role === "owner") go("downloads"); break
        case "server": if (App.role === "owner") go("server"); break
        case "search": go("search"); break
        case "back": back(); break
        case "refresh": reload(); break
        case "sidebar": sidebarShown = !sidebarShown; break
        case "fullscreenwin": win.visibility === Window.FullScreen ? win.showNormal() : win.showFullScreen(); break
        case "close": win.close(); break
        case "help": helpWindow.openAt(0); break
        case "shortcutlist": helpWindow.openAt(1); break
        case "welcome": welcome.open(); break
        case "account": if (m.signedIn) accountMenu.openAt(meButton, 0, -accountMenu.implicitHeight - 6); break
        }
    }
    // The account menu (your name, lower left).
    function setIncognito(on) {
        Async.send(m, "POST", "/api/me/private", { on: on }, me => {
            m.setMe(JSON.stringify(me))
            toast.show(on ? "Incognito is on: nothing you watch here is saved." : "Incognito is off: watching is saved again.")
        })
    }
    AppMenu {
        id: accountMenu
        flat: true
        accent: Theme.accent
        dark: Theme.dark
        popupType: Popup.Item
        model: [{ title: "Account", items: [
            // Kids (and guests) get no Incognito: their watching always counts.
            Object.assign(mk("incognito", "Incognito", "view-hidden|view-private"), { checkable: true, checked: win.me.private === true, inWindow: App.role === "owner" || App.role === "adult" }),
            { separator: true, inWindow: App.role === "owner" || App.role === "adult" },
            Object.assign(mk("server", "Server Settings…", "preferences-system|configure"), { enabled: App.role === "owner" }),
            mk("settings", "App Settings…", "preferences-desktop|configure"),
            { separator: true },
            mk("signin", "Switch Server or Account…", "system-switch-user|user-identity"),
            mk("signout", "Sign Out", "system-log-out")
        ] }]
        onTriggered: id => {
            if (id === "incognito") win.setIncognito(!(win.me.private === true))
            else if (id === "signin") signIn.open()
            else win.act(id)
        }
    }
    GlobalMenuBar { id: globalMenu; window: win; model: win.menuModel; onTriggered: id => win.act(id) }
    onVisibleChanged: if (visible) Qt.callLater(globalMenu.attach)
    AppMenu {
        id: appMenu
        model: win.menuModel
        onTriggered: id => win.act(id)
        accent: Theme.accent
        dark: Theme.dark
        popupType: Popup.Item
    }

    // ---- keyboard (not while playing: the player has its own keys) ----
    Repeater {
        model: ["home", "discover", "movies", "shows", "sports", "search", "back", "refresh", "settings", "fullscreenwin", "close", "quit", "help", "shortcutlist"]
        delegate: Item {
            required property string modelData
            Shortcut {
                sequences: (Help.entry(parent.modelData) || { keys: [] }).keys
                enabled: !win.anySheet && !player.active
                onActivated: win.act(parent.modelData)
            }
        }
    }
    Shortcut { sequences: ["Esc", "Backspace"]; enabled: !win.anySheet && !player.active && win.titleStack.length > 0 && !search.activeFocus; onActivated: win.back() }

    // ---- the window ----
    Item {
        id: shell
        anchors.fill: parent
        // A thousandth of a pixel: text never lands exactly on a half
        // device pixel at 130% (round letters dropped a pixel).
        anchors.topMargin: 0.001
        transform: Translate { x: 0.001 }
        visible: !player.active

        // Toolbar.
        Rectangle {
            id: toolbar
            width: parent.width
            height: Theme.toolbarHeight
            color: Theme.toolbar
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.separator }
            // Drag to move, double-click to maximize, right-click for the
            // window menu; minimize, maximize and close at the right end.
            ChromeTitleArea { anchors.fill: parent; window: win; menuDark: Theme.dark; menuAccent: Theme.accent }
            ChromeButtons {
                id: winButtons
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                window: win
                fg: Theme.fg
                bg: Theme.toolbar
            }
            Row {
                anchors.left: parent.left
                anchors.leftMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                GButton {
                    iconName: "sidebar-show|view-left-pane"
                    tip: "Show or hide the sidebar"
                    checked: win.sidebarShown
                    onClicked: win.sidebarShown = !win.sidebarShown
                }
                GButton {
                    iconName: "go-previous"
                    enabled: win.titleStack.length > 0
                    tip: Help.tip("Back", "back")
                    onClicked: win.back()
                }
                GLabel {
                    anchors.verticalCenter: parent.verticalCenter
                    leftPadding: 6
                    text: ({ home: "Home", discover: "Discover", movies: "Movies", shows: "Shows", sports: "Sports", search: "Search",
                             calendar: "Calendar", history: "History", requests: "Requests", downloads: "Downloads", server: "Server Settings" })[win.page]
                    font.bold: true
                    font.pixelSize: Theme.title
                }
            }
            Row {
                anchors.right: winButtons.left
                anchors.rightMargin: 12
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                // Incognito is on: a small red eye (click to turn it off). Turned on
                // from the account menu (your name, lower left).
                AbstractButton {
                    id: incognito
                    visible: win.me.private === true
                    anchors.verticalCenter: parent.verticalCenter
                    width: Theme.controlHeight; height: Theme.controlHeight
                    hoverEnabled: true
                    background: Rectangle { radius: height / 2; color: incognito.hovered ? "#5b1222" : "transparent" }
                    contentItem: Item { GIcon { anchors.centerIn: parent; name: Theme.glyph("view-hidden|view-private"); size: 16; tint: "#ff8a99" } }
                    onClicked: win.setIncognito(false)
                    GTip { visible: incognito.hovered; text: "Incognito is on: nothing you watch here goes into your history. Click to turn it off." }
                }
                GField {
                    id: search
                    width: Math.round(220 * Theme.pt)
                    iconName: "edit-find|system-search"
                    tip: Help.tip("Find a title by name", "search")
                    clearable: true
                    placeholderText: win.page === "discover" ? "Search every movie and show" : "Search the library"
                    // On Discover it searches everything; elsewhere the library.
                    onTextChanged: if (text !== "" && win.page !== "search" && win.page !== "discover") { win.page = "search"; win.titleStack = [] }
                    Keys.onEscapePressed: { text = ""; win.go("home") }
                }
                GButton {
                    id: menuButton
                    iconName: "open-menu|application-menu"
                    tip: "Menu"
                    onClicked: appMenu.openBelow(menuButton)
                }
            }
        }

        // Sidebar.
        Rectangle {
            id: sidebar
            anchors.top: toolbar.bottom
            anchors.bottom: parent.bottom
            width: win.sidebarShown ? Math.round(190 * Theme.pt) : 0
            visible: width > 0
            color: Theme.sidebar
            clip: true
            Behavior on width { enabled: !Theme.reduceMotion; NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
            Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Theme.separator }
            Column {
                x: 10
                y: 12
                width: parent.width - 20
                spacing: 2
                GLabel { leftPadding: 8; text: "Library"; font.pixelSize: Theme.small; font.bold: true; color: Theme.fgSecondary; height: Theme.sidebarRow }
                Repeater {
                    model: [
                        { id: "home", text: "Home", icon: "go-home", tip: "What you're watching and what's new" },
                        { id: "discover", text: "Discover", icon: "compass|applications-internet", tip: "Trending, popular and coming soon, in the library or not: add or stream anything" },
                        { id: "movies", text: "Movies", icon: "video-x-generic", tip: "Every movie" },
                        { id: "shows", text: "Shows", icon: "video-television|video-x-generic", tip: "Every show" },
                        { id: "sports", text: "Sports", icon: "applications-games|trophy", tip: "Leagues and events" }
                    ]
                    delegate: Rectangle {
                        required property var modelData
                        width: parent.width
                        height: Theme.sidebarRow
                        radius: Theme.radius
                        readonly property bool current: win.page === modelData.id
                        color: current ? Theme.selectedInactive : rowHover.hovered ? Theme.hover : "transparent"
                        HoverHandler { id: rowHover }
                        TapHandler { onTapped: win.go(parent.modelData.id) }
                        Row {
                            x: 8
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 8
                            GIcon { name: Theme.glyph(modelData.icon); size: 16; tint: Theme.accent; anchors.verticalCenter: parent.verticalCenter }
                            GLabel { text: modelData.text; anchors.verticalCenter: parent.verticalCenter }
                        }
                        GTip { visible: rowHover.hovered; text: Help.tip(parent.modelData.tip, parent.modelData.id) }
                    }
                }
                Item { width: 1; height: 12 }
                GLabel { leftPadding: 8; text: "Activity"; font.pixelSize: Theme.small; font.bold: true; color: Theme.fgSecondary; height: Theme.sidebarRow }
                Repeater {
                    model: [
                        { id: "calendar", text: "Calendar", icon: "view-calendar|office-calendar", tip: "Episodes, movies and games coming up", owner: false },
                        { id: "history", text: "History", icon: "document-open-recent|appointment-recurring", tip: "What you watched, and Clear History", owner: false },
                        { id: "requests", text: "Requests", icon: "mail-message|dialog-question", tip: "What the family asked for", owner: false },
                        { id: "downloads", text: "Downloads", icon: "folder-download|download", tip: "What qBittorrent and Premiumize are fetching", owner: true },
                        { id: "server", text: "Server Settings", icon: "preferences-system|configure", tip: "Everything the server does, explained", owner: true }
                    ].filter(x => !x.owner || App.role === "owner")
                    delegate: Rectangle {
                        required property var modelData
                        width: parent.width
                        height: Theme.sidebarRow
                        radius: Theme.radius
                        readonly property bool current: win.page === modelData.id && win.openTitle === 0
                        color: current ? Theme.selectedInactive : rowHover2.hovered ? Theme.hover : "transparent"
                        HoverHandler { id: rowHover2 }
                        TapHandler { onTapped: win.go(parent.modelData.id) }
                        Row {
                            x: 8
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 8
                            GIcon { name: Theme.glyph(modelData.icon); size: 16; tint: Theme.accent; anchors.verticalCenter: parent.verticalCenter }
                            GLabel { text: modelData.text; anchors.verticalCenter: parent.verticalCenter }
                        }
                        GTip { visible: rowHover2.hovered; text: parent.modelData.tip }
                    }
                }
            }
            // Who is signed in, at the bottom: click for the account menu.
            AbstractButton {
                id: meButton
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 8
                x: 8
                width: parent.width - 16
                height: Math.round(40 * Theme.pt)
                visible: m.signedIn
                hoverEnabled: true
                background: Rectangle { radius: Theme.radius; color: meButton.down || accountMenu.visible ? Theme.pressed : meButton.hovered ? Theme.hover : "transparent" }
                contentItem: Row {
                    spacing: 8
                    leftPadding: 8
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        width: 26; height: 26; radius: 13
                        color: Theme.accent
                        GLabel { anchors.centerIn: parent; text: (win.me.display_name || "?").charAt(0).toUpperCase(); color: "white"; font.bold: true; font.pixelSize: Theme.small }
                    }
                    Column {
                        anchors.verticalCenter: parent.verticalCenter
                        GLabel { text: win.me.display_name || ""; width: sidebar.width - 80; font.weight: Font.DemiBold }
                        GLabel { text: win.me.private ? "Incognito" : (App.role === "owner" ? "Owner" : App.role === "adult" ? "Adult" : App.role === "kid" ? "Kid" : ""); color: win.me.private ? "#ffb3bd" : Theme.fgTertiary; font.pixelSize: Theme.caption }
                    }
                }
                onClicked: accountMenu.openAt(meButton, 0, -accountMenu.implicitHeight - 6)
                GTip { visible: meButton.hovered && !accountMenu.visible; text: "Your account: Incognito, settings, sign out" }
            }
        }

        // Content.
        Item {
            id: content
            anchors.top: toolbar.bottom
            anchors.bottom: parent.bottom
            anchors.left: sidebar.right
            anchors.right: parent.right
            clip: true

            HomeView {
                id: homeView
                signedIn: m.signedIn
                signingIn: m.starting
                onSignInWanted: signIn.open()
                anchors.fill: parent
                visible: win.page === "home" && win.openTitle === 0
                onOpen: i => win.openItem(i)
                onPlay: i => win.playItem(i)
            }
            DiscoverView {
                id: discoverView
                anchors.fill: parent
                visible: win.page === "discover" && win.openTitle === 0
                query: win.page === "discover" ? search.text : ""
                onOpenTitle: id => win.openTitleId(id, false)
                onStreamTitle: id => win.openTitleId(id, true)
                onVisibleChanged: if (visible && rows === null && m.signedIn) reload()
            }
            CalendarView { id: calendarView; anchors.fill: parent; visible: win.page === "calendar" && win.openTitle === 0; onOpenTitle: id => win.openTitleId(id, false) }
            HistoryView { id: historyView; anchors.fill: parent; visible: win.page === "history" && win.openTitle === 0; onOpenTitle: id => win.openTitleId(id, false) }
            RequestsView { id: requestsView; anchors.fill: parent; visible: win.page === "requests" && win.openTitle === 0 }
            DownloadsView { id: downloadsView; anchors.fill: parent; visible: win.page === "downloads" && win.openTitle === 0 }
            ServerSettingsView { id: serverView; anchors.fill: parent; visible: win.page === "server" && win.openTitle === 0 }
            LibraryView {
                id: libraryView
                anchors.fill: parent
                visible: ["movies", "shows", "sports", "search"].indexOf(win.page) >= 0 && win.openTitle === 0
                kind: ({ movies: "movie", shows: "series", sports: "sports", search: "" })[win.page] || ""
                query: win.page === "search" ? search.text : ""
                onOpen: i => win.openItem(i)
                onPlay: i => win.playItem(i)
            }
            TitleView {
                id: titleView
                anchors.fill: parent
                visible: win.openTitle !== 0
                titleId: win.openTitle
                onPlay: req => win.play(req)
                onBack: win.back()
                onSources: t => sourcesSheet.openFor(t)
            }
        }
        Toast {
            id: toast
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 24
            z: 50
        }
    }

    PlayerView {
        id: player
        anchors.fill: parent
        visible: active
        onClosed: {
            if (win.visibility === Window.FullScreen) win.showNormal()
            // What was watched moved on: show it.
            if (win.page === "home") homeView.reload()
            if (win.openTitle) titleView.load()
        }
    }

    // ---- sheets ----
    SignInSheet { id: signIn }
    SourcesSheet { id: sourcesSheet; onStream: req => win.play(req) }
    SettingsSheet { id: settingsSheet }
    KeyGuide { id: keyGuide }
    HelpWindow { id: helpWindow }
    Welcome { id: welcome; onFinished: win.putSetting("welcomed", true) }
    Sheet {
        id: aboutSheet
        title: "Matinee"
        message: "Your home media library on the desktop: browse, play straight from the server with mpv, pick up where you left off.\nVersion " + Qt.application.version
        buttons: [ PushButton { primary: true; text: "OK"; onClicked: aboutSheet.close() } ]
    }

    // ---- test hook: MATINEE_TEST steps, then --screenshot ----
    readonly property string testSpec: m.env("MATINEE_TEST")
    readonly property string shotPath: m.env("MATINEE_SCREENSHOT")
    readonly property bool testing: testSpec !== "" || shotPath !== ""
    property var testSteps: testSpec ? testSpec.split(";").filter(s => s) : []
    property int testWait: 4
    Timer {
        id: testTimer
        interval: 250
        repeat: true
        onTriggered: {
            if (win.testWait > 0) { win.testWait--; return }
            if (m.starting) return
            if (!win.testSteps.length) {
                stop()
                if (win.shotPath) m.grabWindows(win.shotPath)
                Qt.quit()
                return
            }
            const s = win.testSteps.shift()
            const [cmd, arg] = [s.split("=")[0], s.split("=").slice(1).join("=")]
            console.log("matinee test:", s)
            win.testWait = 4
            switch (cmd) {
            case "page": win.go(arg); break
            case "keyguide": keyGuide.openFor(arg); break
            case "title": win.titleStack = [Number(arg)]; break
            case "search": search.text = arg; break
            case "play": win.play(JSON.parse(arg)); break
            case "act": win.act(arg); break
            case "crop": player.setAutoCrop(true, false); break
            case "controls": player.poke(); break
            case "calmode": calendarView.mode = arg; break
            case "tray": trayCalendar.mode = arg || "week"; trayCalendar.popup(); break
            case "traypick": trayCalendar.anchor = new Date(arg + "T12:00:00"); break
            case "hide": win.hide(); break
            case "subpanel": player.showSubtitles(); break
            case "subscale": player.setSubScale(Number(arg)); break
            case "size": { const [w, h] = arg.split("x").map(Number); win.width = w; win.height = h; break }
            case "genre": discoverView.browseGenreOf(arg.split(":")[0], arg.split(":")[1] === "shows"); break
            case "signin": { const [u, pw, dn] = arg.split(":"); Async.call(m, k => m.signIn(k, m.env("MATINEE_SERVER"), u, pw, dn || ""), r => console.log("matinee test: signed in:", r.ok, r.error)); break }
            case "mpv": { const i = arg.indexOf(":"); player.setMpv(arg.slice(0, i), arg.slice(i + 1)); break }
            case "wait": win.testWait = Number(arg || 8); break
            case "shot": m.grabWindows(win.shotPath.replace(".png", "-" + arg + ".png")); break
            case "sheet": { const sh = { settings: settingsSheet, help: helpWindow, welcome: welcome, signin: signIn, about: aboutSheet }; sh[arg].open(); break }
            }
        }
    }

    // Resizing from the edges (no system frame).
    ChromeResizeEdges { anchors.fill: parent; z: 10000; window: win }
}
