import AcornKit
import MatineeClient
import AVFoundation
import AVKit
import SwiftUI
import UIKit
import os

let matineeLog = Logger(subsystem: "com.benwbooth.acorn", category: "matinee")

// MARK: presenting

/// Shows the player full screen, the UIKit way: a presented controller that
/// asks for landscape is the one way iOS reliably turns the screen for it
/// (and back to upright when it closes). The rest of Acorn stays upright.
@MainActor
enum MatineePlayerPresenter {
    private static weak var host: UIViewController?

    static func present(_ play: MatineePlay, model: MatineeModel, subApp: SubAppContext?) {
        guard host == nil, let top = topController() else { return }
        AppHost.setOrientations(.allButUpsideDown)
        let view = MatineePlayer(play: play, close: { close(model: model) })
            .environment(model)
            .environment(\.subApp, subApp)
        let c = PlayerHost(rootView: AnyView(view))
        c.modalPresentationStyle = .fullScreen
        host = c
        top.present(c, animated: true)
    }

    static func close(model: MatineeModel) {
        guard let c = host else { return }
        host = nil
        c.dismiss(animated: true) {
            AppHost.setOrientations(.portrait)
            for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                scene.windows.forEach { $0.rootViewController?.setNeedsUpdateOfSupportedInterfaceOrientations() }
                scene.requestGeometryUpdate(.iOS(interfaceOrientations: .portrait)) { _ in }
            }
            model.playing = nil
        }
    }

    private static func topController() -> UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let scene = scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
        var c = scene?.windows.first { $0.isKeyWindow }?.rootViewController ?? scene?.windows.first?.rootViewController
        while let p = c?.presentedViewController { c = p }
        return c
    }
}

/// The player's controller: landscape when it opens, either way after.
final class PlayerHost: UIHostingController<AnyView> {
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .allButUpsideDown }
    override var preferredInterfaceOrientationForPresentation: UIInterfaceOrientation { .landscapeRight }
    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
    }
}

// MARK: the player

/// Full-screen video with its own controls (one set, nothing on top of
/// another): Close, title, subtitles (the stream's own tracks, AI Auto
/// Sync, size), audio, Auto Crop, AirPlay, picture in picture, ±10 s,
/// play/pause and a scrubber over the whole film. Reports where you are
/// every 10 s.
struct MatineePlayer: View {
    @Environment(MatineeModel.self) private var model
    @Environment(\.subApp) private var subApp
    let play: MatineePlay
    let close: () -> Void
    @State private var session = MatineeSession()
    @State private var controlsShown = true
    @State private var hideTask: Task<Void, Never>?
    @State private var scrubbing: Double?
    @State private var scrubSettle: Task<Void, Never>?
    @State private var fill = false
    @AppStorage("matinee.subScale") private var subScale = 1.0

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if let player = session.player {
                PlayerLayerView(player: player, fill: fill, crop: session.crop, session: session)
                    .ignoresSafeArea()
                    .contentShape(Rectangle())
                    .onTapGesture(count: 2) { fill.toggle() }
                    .onTapGesture { toggleControls() }
                // Subtitles, drawn here at the chosen size, clear of the controls.
                if !session.cueText.isEmpty {
                    Text(session.cueText)
                        .font(.system(size: 21 * subScale, weight: .semibold))
                        .foregroundStyle(.white)
                        .multilineTextAlignment(.center)
                        .shadow(color: .black, radius: 2)
                        .shadow(color: .black.opacity(0.8), radius: 6)
                        .padding(.horizontal, 48)
                        .padding(.bottom, controlsShown ? 92 : 24)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                        .allowsHitTesting(false)
                        .animation(.easeInOut(duration: 0.2), value: controlsShown)
                }
                if session.buffering {
                    ProgressView().tint(.white).controlSize(.large).allowsHitTesting(false)
                }
                controls.opacity(controlsShown ? 1 : 0).allowsHitTesting(controlsShown)
                    .animation(.easeInOut(duration: 0.2), value: controlsShown)
                if let note = session.note {
                    Text(note).font(.callout.weight(.medium)).foregroundStyle(.white)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 14).padding(.vertical, 9)
                        .background(.ultraThinMaterial, in: .capsule)
                        .frame(maxHeight: .infinity, alignment: .top).padding(.top, 70)
                        .allowsHitTesting(false)
                }
                if let secs = session.upNextIn {
                    VStack(spacing: 12) {
                        Text("Up next in \(secs) s").font(.headline)
                        HStack(spacing: 12) {
                            Button("Cancel") { session.cancelUpNext() }.buttonStyle(.bordered)
                            Button("Play Now") { Task { await session.playNext(model: model) } }.buttonStyle(.borderedProminent)
                        }
                    }
                    .foregroundStyle(.white)
                    .padding(20)
                    .background(.ultraThinMaterial, in: .rect(cornerRadius: 16))
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
                    .padding(.trailing, 24).padding(.bottom, 110)
                }
            } else if let error = session.error {
                VStack(spacing: 14) {
                    Image(systemName: "exclamationmark.triangle").font(.largeTitle)
                    Text(error).multilineTextAlignment(.center)
                    Button("Close", action: close).buttonStyle(.bordered)
                }
                .foregroundStyle(.white).padding()
            } else {
                VStack(spacing: 12) {
                    ProgressView().tint(.white)
                    Text(play.name.isEmpty ? "Starting…" : play.name).foregroundStyle(.white.opacity(0.8))
                    Button("Cancel", action: close).buttonStyle(.bordered).tint(.white).padding(.top, 20)
                }
            }
        }
        .statusBarHidden()
        .task {
            subApp?.media.willPlay(.matinee, selfManaged: true)
            #if DEBUG
            // Simulator tests: `-matineeTestFill 1` starts filling the screen.
            if UserDefaults.standard.bool(forKey: "matineeTestFill") { fill = true }
            #endif
            session.subScale = subScale
            await session.start(play.target, model: model)
            showControls()
        }
        .onChange(of: subScale) { _, v in session.subScale = v }
        .onDisappear {
            hideTask?.cancel()
            session.finish(model: model)
            subApp?.media.stopped(.matinee)
            model.watched()
        }
    }

    // MARK: showing and hiding

    private func toggleControls() {
        if controlsShown { controlsShown = false; hideTask?.cancel() } else { showControls() }
    }

    private func showControls() {
        controlsShown = true
        hideTask?.cancel()
        hideTask = Task {
            try? await Task.sleep(for: .seconds(4))
            // Not playing yet (still starting, or stalled)? Keep checking: they
            // go once the video has been playing a moment, while nobody's
            // scrubbing; only a pause by the person keeps them up.
            var playingFor = 0
            while !Task.isCancelled {
                if scrubbing == nil, session.playing, !session.buffering {
                    playingFor += 1
                    if playingFor >= 2 { controlsShown = false; return }
                } else {
                    playingFor = 0
                }
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }

    // MARK: the controls

    private var controls: some View {
        ZStack {
            LinearGradient(colors: [.black.opacity(0.65), .clear, .clear, .black.opacity(0.7)], startPoint: .top, endPoint: .bottom)
                .ignoresSafeArea().allowsHitTesting(false)
            VStack(spacing: 0) {
                topBar
                Spacer()
                middle
                Spacer()
                bottomBar
            }
            .padding(.horizontal, 20).padding(.vertical, 10)
        }
        .foregroundStyle(.white)
    }

    private var topBar: some View {
        HStack(spacing: 14) {
            button("xmark", label: "Close", action: close)
            VStack(alignment: .leading, spacing: 1) {
                Text(session.info?["title"].string ?? play.name).font(.headline).lineLimit(1)
                if let s = session.info?["subtitle"].string, !s.isEmpty {
                    Text(s).font(.subheadline).foregroundStyle(.white.opacity(0.7)).lineLimit(1)
                }
            }
            Spacer()
            Menu { trackMenu } label: { icon(session.subtitleOn ? "captions.bubble.fill" : "captions.bubble") }
                .accessibilityLabel("Subtitles and audio")
                .simultaneousGesture(TapGesture().onEnded { hideTask?.cancel() })
            Button {
                session.toggleAutoCrop(model: model)
                showControls()
            } label: {
                icon("crop").foregroundStyle(session.autoCrop ? Color(red: 0.98, green: 0.72, blue: 0.28) : .white)
            }
            .accessibilityLabel(session.autoCrop ? "Cropped: show the whole picture" : "Auto Crop: trim the black bars now")
            AirPlayButton().frame(width: 40, height: 40)
            if session.pipPossible {
                button("pip.enter", label: "Picture in Picture") { session.togglePiP() }
            }
        }
    }

    private var middle: some View {
        HStack(spacing: 56) {
            button("gobackward.10", label: "Back 10 seconds", size: 30) { session.skip(-10); showControls() }
            button(session.playing ? "pause.fill" : "play.fill", label: session.playing ? "Pause" : "Play", size: 44) {
                session.togglePlay(); showControls()
            }
            button("goforward.10", label: "Forward 10 seconds", size: 30) { session.skip(10); showControls() }
        }
        .overlay(alignment: .trailing) {
            if session.hasNext {
                button("forward.end.fill", label: "Next episode", size: 24) { Task { await session.playNext(model: model) } }
                    .offset(x: 84)
            }
        }
    }

    private var bottomBar: some View {
        let total = max(session.duration, 1)
        let shown = scrubbing ?? session.time
        return VStack(spacing: 4) {
            // The seek goes out once the thumb rests a moment, not only when
            // the drag ends: on the phone the end of a drag didn't always
            // reach onEditingChanged, and the seek never happened.
            Slider(value: Binding(get: { min(shown, total) }, set: { v in
                scrubbing = v
                hideTask?.cancel()
                session.scrub(to: v)
                scrubSettle?.cancel()
                scrubSettle = Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(400))
                    guard !Task.isCancelled else { return }
                    commitScrub("rested")
                }
            }), in: 0...total) { editing in
                matineeLog.notice("scrub: editing=\(editing, privacy: .public) at=\(scrubbing ?? -1, privacy: .public)")
                if editing {
                    hideTask?.cancel()
                } else {
                    commitScrub("released")
                }
            }
            .tint(Color(red: 0.98, green: 0.72, blue: 0.28))
            HStack {
                Text(clock(shown)).monospacedDigit()
                Spacer()
                Text("-" + clock(max(0, total - shown))).monospacedDigit()
            }
            .font(.caption).foregroundStyle(.white.opacity(0.8))
        }
    }

    /// Seeks to where the scrubber was dragged (once per drag position).
    private func commitScrub(_ why: String) {
        scrubSettle?.cancel()
        guard let t = scrubbing else { return }
        matineeLog.notice("scrub: seek \(why, privacy: .public) to=\(t, privacy: .public)")
        session.seek(to: t, exact: false)
        scrubbing = nil
        showControls()
    }

    @ViewBuilder private var trackMenu: some View {
        Section("Subtitles") {
            check("Off", on: !session.subtitleOn) { session.pickSubtitle(nil, model: model) }
            ForEach(session.subtitleChoices) { s in
                check(s.name, on: session.currentSubtitle == s.id) { session.pickSubtitle(s, model: model) }
            }
        }
        // Your account's choice (every Matinee app starts videos with it).
        Section("Every Video Starts With") {
            Toggle("Subtitles On", isOn: Binding(get: { session.prefOn }, set: { session.setPrefs(on: $0, language: nil, model: model) }))
            Menu("Language: \(MatineeSession.languageName(session.prefLanguage))") {
                ForEach(MatineeSession.languages, id: \.0) { code, name in
                    check(name, on: session.prefLanguage == code) { session.setPrefs(on: nil, language: code, model: model) }
                }
            }
        }
        if session.canSync {
            Section {
                Button("AI Auto Sync", systemImage: "waveform.badge.magnifyingglass") { session.autoSync(model: model) }
            } footer: {
                Text("Lines these subtitles up with the speech using Whisper, translating the speech for English subtitles on other languages.")
            }
        }
        Section("Subtitle Size: \(Int((subScale * 100).rounded()))%") {
            Button("Smaller", systemImage: "textformat.size.smaller") { subScale = max(0.3, ((subScale - 0.1) * 10).rounded() / 10) }
            Button("Bigger", systemImage: "textformat.size.larger") { subScale = min(2.5, ((subScale + 0.1) * 10).rounded() / 10) }
            if subScale != 1 { Button("Normal Size", systemImage: "arrow.uturn.backward") { subScale = 1 } }
        }
        let audio = session.info?["audio"].array ?? []
        if audio.count > 1 {
            Section("Audio") {
                ForEach(audio, id: \.self) { a in
                    let index = a["index"].int
                    check(trackName(a), on: index == session.info?["audio_selected"].int) {
                        Task { await session.switchAudio(index, model: model) }
                    }
                }
            }
        }
    }

    private func button(_ symbol: String, label: String, size: CGFloat = 20, action: @escaping () -> Void) -> some View {
        Button(action: action) { icon(symbol, size: size) }.accessibilityLabel(label)
    }

    private func icon(_ symbol: String, size: CGFloat = 20) -> some View {
        Image(systemName: symbol).font(.system(size: size, weight: .semibold))
            .frame(width: max(40, size + 16), height: max(40, size + 16))
            .contentShape(Rectangle())
    }

    private func check(_ title: String, on: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            if on { Label(title, systemImage: "checkmark") } else { Text(title) }
        }
    }

    private func trackName(_ t: J) -> String {
        var parts = [t["title"].string, t["language"].string.uppercased()].filter { !$0.isEmpty }
        if parts.isEmpty { parts = ["Track \(t["index"].int + 1)"] }
        if t["channels"].int > 0 { parts.append("\(t["channels"].int) ch") }
        return parts.joined(separator: " · ")
    }

    private func clock(_ s: Double) -> String {
        let t = Int(s.isFinite ? max(0, s) : 0)
        let h = t / 3600, m = t / 60 % 60, sec = t % 60
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, sec) : String(format: "%d:%02d", m, sec)
    }
}

// MARK: the session

/// A subtitle the player offers: text ones (WebVTT from the server, drawn
/// here at the chosen size) and picture ones (burned in by the server).
struct MatineeSubtitle: Identifiable {
    let id: String
    let name: String
    /// The server's track (index among the file's subtitles, 2000+ saved).
    let track: J
    var isText: Bool { !track["image"].bool && !track["url"].string.isEmpty }
}

/// One subtitle line and when it shows (film time).
struct MatineeCue {
    let start: Double
    let end: Double
    let text: String
}

/// One playing session on the server (a new one for another audio track, a
/// burned-in picture subtitle, or re-synced subtitles).
@MainActor
@Observable
final class MatineeSession: NSObject {
    var player: AVPlayer?
    var error: String?
    private(set) var info: J?
    private(set) var time = 0.0
    private(set) var playing = false
    private(set) var buffering = false
    private(set) var subtitleChoices: [MatineeSubtitle] = []
    private(set) var currentSubtitle: String?
    private(set) var pipPossible = false
    /// The subtitle line showing now ("" none).
    private(set) var cueText = ""
    var note: String?
    var subScale = 1.0
    var subtitleOn: Bool { currentSubtitle != nil }
    /// Auto Crop is on for this video (remembered per title on the server,
    /// shared with the web and desktop players).
    private(set) var autoCrop = false
    /// The picture without its black bars: top, bottom, left and right as
    /// fractions of the frame (nil: the whole picture).
    private(set) var crop: [Double]?
    @ObservationIgnored private var cropTask: Task<Void, Never>?
    /// Auto Sync works on text subtitles (a picture one has no lines to move).
    var canSync: Bool { subtitleChoices.first { $0.id == currentSubtitle }?.isText ?? false }

    private var target: PlayTarget?
    private var cues: [MatineeCue] = []
    /// Playing, as far as the person is concerned (paused only by them).
    private var wantsPlay = true
    /// The preferred subtitles were already picked for this video (a restart
    /// for another audio track keeps what the person chose).
    private var autoPicked = false
    /// Checks for a stall while nothing moves (the time observer doesn't fire then).
    private var stallWatch: Task<Void, Never>?
    private var stallTicks = 0
    /// Where a seek is going while AVPlayer fetches it: the clock shows it
    /// and the old picture doesn't play on meanwhile.
    private var pendingSeek: Double?
    /// Dragging the scrubber: where the thumb is now (previews follow it).
    private var scrubTarget: Double?
    /// A preview seek is on its way (they go one at a time).
    private var scrubInFlight = false
    private var cueLoad: Task<Void, Never>?
    private var observer: Any?
    private var endObserver: NSObjectProtocol?
    @ObservationIgnored private var statusObserver: NSKeyValueObservation?
    private var lastReport = Date.distantPast
    private var ended = false
    /// The episode ended and the next one starts in this many seconds.
    var upNextIn: Int?
    @ObservationIgnored private var upNextTask: Task<Void, Never>?
    var hasNext: Bool { (info?["next_episode"].int ?? 0) > 0 }
    private var noteTask: Task<Void, Never>?
    @ObservationIgnored weak var layer: AVPlayerLayer? { didSet { if layer !== oldValue { setUpPiP() } } }
    @ObservationIgnored private var pip: AVPictureInPictureController?
    /// A subtitle to pick again once a new stream is up (by name).
    private var reselect: String?

    var duration: Double { info?["duration"].double ?? 0 }
    /// Where the stream's time 0 is in the video: an older-style HLS stream
    /// starts at `start`; a whole-film one (vod) keeps the video's times.
    private var offset: Double {
        guard let info, info["hls"].bool, !info["vod"].bool else { return 0 }
        return info["start"].double
    }
    private var position: Double { offset + (player?.currentTime().seconds ?? 0).nanToZero }

    func start(_ target: PlayTarget, model: MatineeModel) async {
        self.target = target
        do {
            let reply = J(json: try await model.client.play(target: target))
            info = reply
            #if DEBUG
            // Simulator tests: `-matineeTestAutoCrop 1` starts with Auto Crop on.
            if UserDefaults.standard.bool(forKey: "matineeTestAutoCrop") { autoCrop = true }
            #endif
            guard let url = URL(string: model.client.absolute(path: reply["url"].string)) else {
                error = "The server sent no stream."
                return
            }
            let asset = AVURLAsset(url: url, options: assetOptions(model))
            let item = AVPlayerItem(asset: asset)
            item.externalMetadata = metadata(reply)
            let p = AVPlayer(playerItem: item)
            p.allowsExternalPlayback = true
            // AVPlayer's own judgement of when to start (starting without it
            // left the picture frozen); 1080p from the home server is quick.
            item.preferredForwardBufferDuration = 30
            try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .moviePlayback)
            try? AVAudioSession.sharedInstance().setActive(true)
            let resume = reply["resume"].double - offset
            // Straight to the resume point, without waiting for it here: the
            // player shows at once and starts when that piece arrives.
            player = p
            time = reply["resume"].double
            wantsPlay = true
            // Play once the jump to the resume point has landed.
            if resume > 1 {
                p.seek(to: CMTime(seconds: resume, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .positiveInfinity) { [weak p] _ in
                    Task { @MainActor in p?.play() }
                }
            } else {
                p.play()
            }
            stallWatch?.cancel()
            stallWatch = Task { [weak self] in
                while !Task.isCancelled {
                    try? await Task.sleep(for: .milliseconds(250))
                    self?.resumeIfStalled()
                }
            }
            // A stream AVPlayer can't play says why, instead of spinning.
            statusObserver = item.observe(\.status, options: [.new]) { [weak self] item, _ in
                guard item.status == .failed else { return }
                let why = item.error?.localizedDescription ?? "The video couldn't be played."
                let log = item.errorLog()?.events.last.map { " (\($0.errorStatusCode): \($0.errorComment ?? ""))" } ?? ""
                Task { @MainActor in self?.error = why + log; self?.player = nil }
            }
            observer = p.addPeriodicTimeObserver(forInterval: CMTime(seconds: 0.2, preferredTimescale: 600), queue: .main) { [weak self] _ in
                MainActor.assumeIsolated {
                    guard let self, let player = self.player else { return }
                    if let pending = self.pendingSeek {
                        self.time = pending
                        self.playing = self.wantsPlay
                        self.buffering = true
                    } else {
                        self.time = self.position
                        self.showCue(at: self.position)
                        self.playing = player.timeControlStatus != .paused
                        self.buffering = player.timeControlStatus == .waitingToPlayAtSpecifiedRate
                    }
                    self.report(model: model)
                }
            }
            endObserver = NotificationCenter.default.addObserver(forName: .AVPlayerItemDidPlayToEndTime, object: item, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.ended = true
                    self?.report(model: model, force: true)
                    self?.countDownToNext(model: model)
                }
            }
            loadSubtitles(reply: reply, model: model)
            if autoCrop { detectCrop() }
        } catch MatineeError.SignIn {
            error = "Sign in to Matinee again."
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// The file's subtitles: text ones (drawn here) and picture ones.
    private func loadSubtitles(reply: J, model: MatineeModel) {
        subtitleChoices = reply["subtitles"].array.map { t in
            var parts = [t["title"].string, t["language"].string.uppercased()].filter { !$0.isEmpty }
            if parts.isEmpty { parts = ["Subtitles \(t["index"].int + 1)"] }
            if t["forced"].bool { parts.append("forced") }
            if t["image"].bool { parts.append("picture") }
            return MatineeSubtitle(id: "s\(t["index"].int)", name: parts.joined(separator: " · "), track: t)
        }
        if let burned = target?.burnSubtitle {
            currentSubtitle = "s\(burned)"
        } else if let keep = reselect, let s = subtitleChoices.first(where: { $0.id == keep && $0.isText }) {
            currentSubtitle = s.id
            loadCues(s, model: model)
        }
        reselect = nil
        Task {
            await loadPrefs(model: model)
            if currentSubtitle == nil, target?.burnSubtitle == nil, !autoPicked { autoPick(model: model) }
        }
    }

    /// The subtitle languages offered for the account setting (ISO 639-2).
    static let languages: [(String, String)] = [
        ("eng", "English"), ("spa", "Spanish"), ("fre", "French"), ("ger", "German"), ("ita", "Italian"), ("por", "Portuguese"),
        ("dut", "Dutch"), ("swe", "Swedish"), ("nor", "Norwegian"), ("dan", "Danish"), ("fin", "Finnish"), ("pol", "Polish"),
        ("rus", "Russian"), ("ukr", "Ukrainian"), ("gre", "Greek"), ("tur", "Turkish"), ("ara", "Arabic"), ("heb", "Hebrew"),
        ("hin", "Hindi"), ("jpn", "Japanese"), ("kor", "Korean"), ("chi", "Chinese"), ("tha", "Thai"), ("vie", "Vietnamese"),
    ]
    static func languageName(_ code: String) -> String {
        languages.first { $0.0 == code }?.1 ?? (code.isEmpty ? "Not set" : code.uppercased())
    }

    /// The account's subtitle choice, from the server (`Me`).
    private(set) var prefOn = false
    private(set) var prefLanguage = ""

    private func loadPrefs(model: MatineeModel) async {
        guard let me = try? await model.client.call(method: "GET", path: "/api/me", body: nil) else { return }
        let j = J(json: me)
        prefOn = j["subtitles"].string == "on"
        prefLanguage = j["subtitle_language"].string
    }

    /// Changes the account's choice (PATCH /api/me); turning it on picks
    /// that language's subtitles for this video too.
    func setPrefs(on: Bool?, language: String?, model: MatineeModel) {
        if let on { prefOn = on }
        if let language { prefLanguage = language }
        var body: [String: Any] = [:]
        if let on { body["subtitles"] = on ? "on" : "off" }
        if let language { body["subtitle_language"] = language }
        let client = model.client
        let text = J.object(body)
        Task { _ = try? await client.call(method: "PATCH", path: "/api/me", body: text) }
        if prefOn, (on == true || language != nil) {
            autoPicked = false
            autoPick(model: model)
        }
    }

    /// Picks the preferred language's subtitles once per video: a regular
    /// text track first, then SDH, then forced-only, then a picture one
    /// (burned in by the server).
    private func autoPick(model: MatineeModel) {
        guard prefOn else { return }
        let want = prefLanguage.isEmpty ? "eng" : prefLanguage
        autoPicked = true
        let two = String(want.prefix(2))
        let mine = subtitleChoices.filter {
            let l = $0.track["language"].string.lowercased()
            return l == want || l == two || l.hasPrefix(two + "-") || (l == "eng" && want == "en")
        }
        func sdh(_ s: MatineeSubtitle) -> Bool {
            let t = (s.track["title"].string + " " + s.name).lowercased()
            return t.contains("sdh") || t.contains("hearing") || t.contains("cc")
        }
        let order = mine.filter { $0.isText && !$0.track["forced"].bool && !sdh($0) }
            + mine.filter { $0.isText && !$0.track["forced"].bool && sdh($0) }
            + mine.filter { $0.isText && $0.track["forced"].bool }
            + mine.filter { !$0.isText }
        if let s = order.first { pickSubtitle(s, model: model) }
    }

    /// A text subtitle's lines (WebVTT; the server reads a track out of the
    /// file when playing starts, so the first ask may wait for that).
    private func loadCues(_ s: MatineeSubtitle, model: MatineeModel) {
        cues = []
        cueText = ""
        cueLoad?.cancel()
        let url = model.client.absolute(path: s.track["url"].string)
        let token = model.client.token()
        let id = s.id
        cueLoad = Task {
            for attempt in 0..<4 {
                guard let u = URL(string: url) else { return }
                var req = URLRequest(url: u, timeoutInterval: 300)
                if !token.isEmpty { req.setValue("matinee_session=\(token)", forHTTPHeaderField: "Cookie") }
                if let (data, resp) = try? await URLSession.shared.data(for: req), (resp as? HTTPURLResponse)?.statusCode == 200 {
                    let parsed = Self.parseVTT(String(decoding: data, as: UTF8.self))
                    guard !Task.isCancelled, currentSubtitle == id else { return }
                    cues = parsed
                    if parsed.isEmpty { show("Those subtitles have no lines.") }
                    return
                }
                if Task.isCancelled { return }
                try? await Task.sleep(for: .seconds(Double(attempt + 1) * 2))
            }
            if currentSubtitle == id { show("Couldn't load those subtitles.") }
        }
    }

    private func showCue(at t: Double) {
        guard !cues.isEmpty, t.isFinite else {
            if !cueText.isEmpty { cueText = "" }
            return
        }
        let text = cues.filter { $0.start <= t && t < $0.end }.map(\.text).joined(separator: "\n")
        if text != cueText { cueText = text }
    }

    /// WebVTT's cues: times (mm:ss.mmm or hh:mm:ss.mmm) and text, tags out.
    nonisolated static func parseVTT(_ vtt: String) -> [MatineeCue] {
        func seconds(_ s: Substring) -> Double? {
            let parts = s.trimmingCharacters(in: .whitespaces).split(separator: " ").first?.split(separator: ":") ?? []
            guard !parts.isEmpty else { return nil }
            var total = 0.0
            for p in parts { guard let v = Double(p.replacingOccurrences(of: ",", with: ".")) else { return nil }; total = total * 60 + v }
            return total
        }
        var out: [MatineeCue] = []
        let lines = vtt.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
        var i = 0
        while i < lines.count {
            let line = lines[i]
            if let r = line.range(of: "-->"), let a = seconds(line[..<r.lowerBound]), let b = seconds(line[r.upperBound...]) {
                var text: [String] = []
                i += 1
                while i < lines.count, !lines[i].trimmingCharacters(in: .whitespaces).isEmpty {
                    text.append(lines[i].replacingOccurrences(of: "<[^>]+>", with: "", options: .regularExpression))
                    i += 1
                }
                if !text.isEmpty { out.append(MatineeCue(start: a, end: b, text: text.joined(separator: "\n"))) }
            }
            i += 1
        }
        return out
    }

    // MARK: transport

    func togglePlay() {
        guard let player else { return }
        // Mid-seek: only remember the wish; the seek starts it when it lands.
        if pendingSeek != nil {
            wantsPlay.toggle()
            playing = wantsPlay
            return
        }
        wantsPlay = player.timeControlStatus == .paused
        if wantsPlay { player.play() } else { player.pause() }
        playing = wantsPlay
    }

    /// Starting without waiting for a cushion means AVPlayer may stall when
    /// the video isn't in yet, and a stalled AVPlayer doesn't go on by
    /// itself: as soon as two seconds past here are loaded, play again.
    private func resumeIfStalled() {
        if let player, let item = player.currentItem {
            stallTicks += 1
            if stallTicks % 8 == 0 {
                let ranges = item.loadedTimeRanges.map(\.timeRangeValue).map { String(format: "%.1f-%.1f", $0.start.seconds, $0.end.seconds) }.joined(separator: ",")
                matineeLog.notice("state: status=\(item.status.rawValue, privacy: .public) tcs=\(player.timeControlStatus.rawValue, privacy: .public) why=\(player.reasonForWaitingToPlay?.rawValue ?? "-", privacy: .public) rate=\(player.rate, privacy: .public) t=\(player.currentTime().seconds, privacy: .public) loaded=\(ranges, privacy: .public) keepUp=\(item.isPlaybackLikelyToKeepUp, privacy: .public) empty=\(item.isPlaybackBufferEmpty, privacy: .public) err=\(item.error?.localizedDescription ?? "-", privacy: .public)")
            }
        }
        guard pendingSeek == nil, scrubTarget == nil, wantsPlay, let player, let item = player.currentItem, player.timeControlStatus == .paused else { return }
        let now = player.currentTime().seconds
        let ready = item.loadedTimeRanges.map(\.timeRangeValue).contains { r in
            r.start.seconds <= now + 0.2 && r.end.seconds >= now + 2
        }
        if ready || item.isPlaybackLikelyToKeepUp || item.isPlaybackBufferFull { player.play() }
    }

    /// Taps while a seek is still loading add up from where it's going.
    func skip(_ s: Double) { seek(to: (pendingSeek ?? position) + s) }

    /// The picture follows the thumb while it's dragged: quick seeks to the
    /// nearest keyframe, one at a time, always to where the thumb is now.
    /// They also bring that part of the file to the server early, so the
    /// seek when the thumb rests finds it there. (Not for HLS streams: each
    /// far jump restarts the server's ffmpeg.)
    func scrub(to t: Double) {
        guard let player, !(info?["hls"].bool ?? false) else { return }
        if scrubTarget == nil { player.pause() }
        scrubTarget = t
        guard !scrubInFlight else { return }
        scrubInFlight = true
        let to = CMTime(seconds: max(0, min(t, duration - 1) - offset), preferredTimescale: 600)
        player.seek(to: to, toleranceBefore: .positiveInfinity, toleranceAfter: .positiveInfinity) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                self.scrubInFlight = false
                if let next = self.scrubTarget, next != t { self.scrub(to: next) }
            }
        }
    }

    /// `exact: false` (the scrubber): land on the keyframe at or up to 10 s
    /// before the spot, which plays at once instead of first fetching
    /// everything from that keyframe up to the exact frame.
    func seek(to t: Double, exact: Bool = true) {
        guard let player else { return }
        scrubTarget = nil
        let target = min(max(0, t), max(0, duration - 1))
        time = target
        let to = max(0, target - offset)
        let seekable = player.currentItem?.seekableTimeRanges.map(\.timeRangeValue).map { String(format: "%.1f-%.1f", $0.start.seconds, $0.end.seconds) }.joined(separator: ",") ?? "-"
        matineeLog.notice("seek: asked=\(t, privacy: .public) target=\(target, privacy: .public) to=\(to, privacy: .public) duration=\(self.duration, privacy: .public) offset=\(self.offset, privacy: .public) now=\(player.currentTime().seconds, privacy: .public) seekable=\(seekable, privacy: .public)")
        // Hold the picture while the new spot loads (AVPlayer otherwise
        // plays on from where it was until the far piece arrives).
        pendingSeek = target
        buffering = true
        player.pause()
        let before = exact ? CMTime.zero : CMTime(seconds: 10, preferredTimescale: 600)
        player.seek(to: CMTime(seconds: to, preferredTimescale: 600), toleranceBefore: before, toleranceAfter: .zero) { [weak self, weak player] done in
            matineeLog.notice("seek done: finished=\(done, privacy: .public) now=\(player?.currentTime().seconds ?? -1, privacy: .public)")
            // A later seek replaced this one (finished=false): it finishes that.
            guard done else { return }
            Task { @MainActor in
                guard let self, self.pendingSeek == target else { return }
                self.pendingSeek = nil
                if self.wantsPlay { self.player?.play() }
            }
        }
    }

    // MARK: subtitles and audio

    func pickSubtitle(_ s: MatineeSubtitle?, model: MatineeModel) {
        let burned = target?.burnSubtitle != nil
        guard let s else {
            currentSubtitle = nil
            cues = []
            cueText = ""
            if burned, var t = target { t.burnSubtitle = nil; Task { await restart(t, model: model) } }
            return
        }
        if s.isText {
            currentSubtitle = s.id
            if burned, var t = target {
                t.burnSubtitle = nil
                reselect = s.id
                Task { await restart(t, model: model) }
            } else {
                loadCues(s, model: model)
            }
        } else if var t = target {
            // A picture subtitle: a stream with it burned in, from here.
            cues = []
            cueText = ""
            t.burnSubtitle = UInt32(s.track["index"].int)
            Task { await restart(t, model: model) }
        }
    }

    /// AI Auto Sync: the server lines the subtitle up with the speech
    /// (Whisper; it translates the speech for English subtitles on another
    /// language), then the stream starts again here with the new timing.
    func autoSync(model: MatineeModel) {
        guard let s = subtitleChoices.first(where: { $0.id == currentSubtitle }), s.isText, let info else { return }
        let client = model.client
        let url = s.track["url"].string
        let track = s.track["index"].int
        let file = info["file_id"].int
        let title = info["title_id"].int
        let language = s.track["language"].string
        show("Syncing subtitles with Whisper… (a minute or two)", for: 900)
        Task {
            do {
                var saved = Self.savedId(url)
                if saved == nil {
                    // A track inside the file: saved beside it first, then synced.
                    _ = try await client.call(method: "POST", path: "/api/subtitles/file/\(file)/extract", body: J.object(["track": track]))
                    let files = J(json: try await client.call(method: "GET", path: "/api/subtitles/title/\(title)", body: nil))
                    saved = Self.savedFor(files, file: file, language: language)
                }
                guard let id = saved else { show("Couldn't find the saved subtitle to sync."); return }
                let msg = J(json: try await client.call(method: "POST", path: "/api/subtitles/saved/\(id)/sync", body: nil)).string
                show(msg.isEmpty ? "Subtitles synced." : msg, for: 8)
                // Show the synced copy (a saved subtitle) straight away.
                let synced = MatineeSubtitle(id: "saved\(id)", name: s.name + " · synced", track: J(["url": "/api/subtitles/saved/\(id)/vtt", "index": 2000 + id, "language": language]))
                if !subtitleChoices.contains(where: { $0.id == synced.id }) { subtitleChoices.append(synced) }
                currentSubtitle = synced.id
                loadCues(synced, model: model)
            } catch {
                show(error.localizedDescription, for: 8)
            }
        }
    }

    private static func savedId(_ url: String) -> Int? {
        guard let r = url.range(of: "/api/subtitles/saved/") else { return nil }
        return Int(url[r.upperBound...].prefix { $0.isNumber })
    }

    /// The copy just saved from the file's track: this file's newest
    /// "extracted" subtitle in that language (GET /api/subtitles/title/{id}
    /// lists each file with what it has).
    private static func savedFor(_ files: J, file: Int, language: String) -> Int? {
        let f = files.array.first { $0["file_id"].int == file }
        let have = (f?["have"].array ?? []).filter { $0["id"].int > 0 && !$0["embedded"].bool }
        let lang = language.lowercased()
        let same = have.filter { lang.isEmpty || $0["language"].string.lowercased() == lang }
        let pick = (same.filter { $0["provider"].string == "extracted" }.max { $0["id"].int < $1["id"].int })
            ?? same.max { $0["id"].int < $1["id"].int }
        return pick.map { $0["id"].int }
    }

    /// Another audio track: the server makes a new stream with it, from here.
    func switchAudio(_ index: Int, model: MatineeModel) async {
        guard var t = target, info?["audio_selected"].int != index else { return }
        t.audio = UInt32(index)
        if let s = subtitleChoices.first(where: { $0.id == currentSubtitle }), s.isText { reselect = s.id }
        await restart(t, model: model)
    }

    // MARK: up next

    /// At the end of an episode: the next one in 10 seconds (Cancel stops it).
    private func countDownToNext(model: MatineeModel) {
        guard hasNext else { return }
        upNextTask?.cancel()
        upNextIn = 10
        upNextTask = Task { [weak self] in
            while let s = self?.upNextIn, s > 0 {
                try? await Task.sleep(for: .seconds(1))
                if Task.isCancelled { return }
                self?.upNextIn = s - 1
            }
            if !Task.isCancelled { await self?.playNext(model: model) }
        }
    }

    func cancelUpNext() {
        upNextTask?.cancel()
        upNextIn = nil
    }

    /// The next episode: from the drive, or (streaming a pack) from the same
    /// release, so a season plays straight through.
    func playNext(model: MatineeModel) async {
        cancelUpNext()
        guard let info, let t = target, info["next_episode"].int > 0 else { return }
        let ns = info["next_source"]
        let src: PlaySource? = ns.isNull || ns["title"].string.isEmpty ? nil : PlaySource(
            title: ns["title"].string,
            magnet: ns["magnet"].isNull ? nil : ns["magnet"].string,
            download: ns["download"].isNull ? nil : ns["download"].string,
            infohash: ns["infohash"].isNull ? nil : ns["infohash"].string,
            indexerId: Int64(ns["indexer_id"].int))
        let next = PlayTarget(titleId: info["title_id"].isNull ? t.titleId : Int64(info["title_id"].int), episodeId: Int64(info["next_episode"].int),
                              fileId: nil, start: 0, audio: nil, maxHeight: t.maxHeight, burnSubtitle: nil,
                              source: src, incognito: t.incognito, debridOnly: false)
        if !ended { report(model: model, force: true) }
        finish(model: model)
        error = nil
        autoCrop = false   // a new video starts uncropped
        crop = nil
        await start(next, model: model)
    }

    private func restart(_ t: PlayTarget, model: MatineeModel) async {
        var t = t
        t.start = position
        let keep = reselect
        finish(model: model)
        reselect = keep
        error = nil
        await start(t, model: model)
    }

    private func show(_ text: String, for seconds: Double = 5) {
        note = text
        noteTask?.cancel()
        noteTask = Task {
            try? await Task.sleep(for: .seconds(seconds))
            if !Task.isCancelled { note = nil }
        }
    }

    // MARK: auto crop

    /// The crop button: a press, not a setting (Ben 2026-12-03). Pressed, it
    /// looks at the picture for about a second and crops; pressed again it
    /// shows the whole picture. Nothing is remembered, and a new video starts
    /// uncropped.
    func toggleAutoCrop(model: MatineeModel) {
        autoCrop.toggle()
        if autoCrop {
            show("Auto Crop: looking for black bars…", for: 3)
            detectCrop()
        } else {
            cropTask?.cancel()
            crop = nil
            show("Showing the whole picture.", for: 3)
        }
    }

    /// Ben's Jellyfin patch, as the web and desktop players do it: look at
    /// three frames ~350 ms apart (all-black ones don't count), keep the
    /// smallest bars seen, and use them only if over half the picture stays.
    /// The frames come from a video output added just for this.
    private func detectCrop() {
        cropTask?.cancel()
        guard let item = player?.currentItem else { return }
        let output = AVPlayerItemVideoOutput(pixelBufferAttributes: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA])
        item.add(output)
        cropTask = Task { [weak self] in
            defer { item.remove(output) }
            var best: [Double]?
            var samples = 0
            // Frames only come while it plays: give a slow start ~30 s.
            var polls = 0
            while samples < 3, polls < 90 {
                polls += 1
                try? await Task.sleep(for: .milliseconds(350))
                if Task.isCancelled { return }
                let t = output.itemTime(forHostTime: CACurrentMediaTime())
                guard output.hasNewPixelBuffer(forItemTime: t),
                      let buffer = output.copyPixelBuffer(forItemTime: t, itemTimeForDisplay: nil) else { continue }
                guard let bars = await Task.detached(operation: { MatineeSession.bars(in: buffer) }).value else { continue }
                samples += 1
                best = best.map { zip($0, bars).map { min($0, $1) } } ?? bars
            }
            guard let self, !Task.isCancelled, self.autoCrop else { return }
            if let found = best.flatMap(Self.cropFor) {
                matineeLog.notice("auto crop: \(found.map { String(format: "%.3f", $0) }.joined(separator: " "), privacy: .public)")
                self.crop = found
                self.show("Cropped: black bars trimmed.", for: 3)
            } else {
                self.crop = nil
                self.autoCrop = false
                self.show("No black bars to trim.", for: 3)
            }
        }
    }

    /// The black bars in one frame (top, bottom, left, right as fractions),
    /// read on a 320-wide grid: a line is black when at most 2% of it is
    /// brighter than 16/255. Nil for an all-black frame.
    nonisolated static func bars(in buffer: CVPixelBuffer) -> [Double]? {
        CVPixelBufferLockBaseAddress(buffer, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(buffer) else { return nil }
        let pw = CVPixelBufferGetWidth(buffer), ph = CVPixelBufferGetHeight(buffer)
        let stride = CVPixelBufferGetBytesPerRow(buffer)
        guard pw > 0, ph > 0 else { return nil }
        let p = base.assumingMemoryBound(to: UInt8.self)
        let w = min(320, pw), h = max(1, min(ph, Int((Double(w) * Double(ph) / Double(pw)).rounded())))
        func bright(_ x: Int, _ y: Int) -> Bool {
            let i = (y * ph / h) * stride + (x * pw / w) * 4
            return 0.0722 * Double(p[i]) + 0.7152 * Double(p[i + 1]) + 0.2126 * Double(p[i + 2]) > 16
        }
        func blackRow(_ y: Int) -> Bool { var n = 0; for x in 0..<w where bright(x, y) { n += 1 }; return Double(n) <= Double(w) * 0.02 }
        func blackCol(_ x: Int) -> Bool { var n = 0; for y in 0..<h where bright(x, y) { n += 1 }; return Double(n) <= Double(h) * 0.02 }
        let halfH = Double(h) / 2, halfW = Double(w) / 2
        var top = 0; while Double(top) < halfH, blackRow(top) { top += 1 }
        var bottom = 0; while Double(bottom) < halfH, blackRow(h - 1 - bottom) { bottom += 1 }
        var left = 0; while Double(left) < halfW, blackCol(left) { left += 1 }
        var right = 0; while Double(right) < halfW, blackCol(w - 1 - right) { right += 1 }
        if Double(top) >= halfH || Double(left) >= halfW { return nil }
        return [Double(top) / Double(h), Double(bottom) / Double(h), Double(left) / Double(w), Double(right) / Double(w)]
    }

    /// The crop to use from the smallest bars seen, or nil when there's
    /// nothing to crop or it would keep half the picture or less.
    nonisolated static func cropFor(_ bars: [Double]) -> [Double]? {
        var b = bars
        // Encoded bars are centred: a one-sided "bar" is dark picture (a
        // night scene's floor), so a pair differing by over 1% keeps the smaller.
        for (x, y) in [(0, 1), (2, 3)] where abs(b[x] - b[y]) > 0.01 {
            b[x] = min(b[x], b[y]); b[y] = b[x]
        }
        // In a little further, so a soft edge doesn't stay visible.
        let c = b.map { $0 > 0.005 ? $0 + 1.0 / 320 : 0 }
        if 1 - c[0] - c[1] < 0.5 || 1 - c[2] - c[3] < 0.5 { return nil }
        return c.allSatisfy({ $0 == 0 }) ? nil : c
    }

    // MARK: picture in picture

    private func setUpPiP() {
        guard let layer, AVPictureInPictureController.isPictureInPictureSupported() else { return }
        let c = AVPictureInPictureController(playerLayer: layer)
        c?.canStartPictureInPictureAutomaticallyFromInline = true
        pip = c
        pipPossible = c != nil
    }

    func togglePiP() {
        guard let pip else { return }
        if pip.isPictureInPictureActive { pip.stopPictureInPicture() } else { pip.startPictureInPicture() }
    }

    // MARK: progress and stopping

    func report(model: MatineeModel, force: Bool = false) {
        guard let info, let player, player.rate > 0 || force else { return }
        guard force || Date().timeIntervalSince(lastReport) > 9 else { return }
        lastReport = Date()
        let client = model.client
        let file = Int64(info["file_id"].int), pos = position, dur = info["duration"].double
        let done = ended, session = info["session"].string
        Task { try? await client.progress(fileId: file, position: pos, duration: dur, ended: done, session: session) }
    }

    func finish(model: MatineeModel) {
        report(model: model, force: true)
        if let observer { player?.removeTimeObserver(observer) }
        if let endObserver { NotificationCenter.default.removeObserver(endObserver) }
        observer = nil
        endObserver = nil
        statusObserver = nil
        player?.pause()
        player = nil
        if let session = info?["session"].string, !session.isEmpty {
            let client = model.client
            Task { try? await client.stop(session: session) }
        }
        info = nil
        cropTask?.cancel()
        subtitleChoices = []
        currentSubtitle = nil
        cueLoad?.cancel()
        stallWatch?.cancel()
        cues = []
        cueText = ""
        ended = false
        cancelUpNext()
    }

    private func assetOptions(_ model: MatineeModel) -> [String: Any] {
        var options: [String: Any] = [:]
        // The stream (and every HLS segment and subtitle) needs the session;
        // the header works where a cookie for an IP-address host isn't sent.
        if let c = model.cookie() { options[AVURLAssetHTTPCookiesKey] = [c] }
        let token = model.client.token()
        if !token.isEmpty { options["AVURLAssetHTTPHeaderFieldsKey"] = ["Cookie": "matinee_session=\(token)"] }
        return options
    }

    /// Title and episode for the Lock Screen.
    private func metadata(_ info: J) -> [AVMetadataItem] {
        func item(_ id: AVMetadataIdentifier, _ value: String) -> AVMetadataItem {
            let m = AVMutableMetadataItem()
            m.identifier = id
            m.value = value as NSString
            m.extendedLanguageTag = "und"
            return m
        }
        var out = [item(.commonIdentifierTitle, info["title"].string)]
        if !info["subtitle"].string.isEmpty { out.append(item(.iTunesMetadataTrackSubTitle, info["subtitle"].string)) }
        return out
    }
}

// MARK: views

/// The picture: an AVPlayerLayer, fitted or filling the screen
/// (double-tap). With Auto Crop the layer is sized and moved so the black
/// bars fall outside this clipped view (as the web player does with CSS):
/// nothing about the stream changes.
struct PlayerLayerView: UIViewRepresentable {
    let player: AVPlayer
    let fill: Bool
    let crop: [Double]?
    let session: MatineeSession

    final class PictureView: UIView {
        override class var layerClass: AnyClass { AVPlayerLayer.self }
        var playerLayer: AVPlayerLayer { layer as! AVPlayerLayer }
    }

    final class LayerView: UIView {
        let picture = PictureView()
        var fill = false
        var crop: [Double]?

        override init(frame: CGRect) {
            super.init(frame: frame)
            clipsToBounds = true
            backgroundColor = .black
            picture.backgroundColor = .black
            addSubview(picture)
        }

        required init?(coder: NSCoder) { fatalError() }

        override func layoutSubviews() {
            super.layoutSubviews()
            picture.frame = pictureFrame()
            picture.playerLayer.videoGravity = fill ? .resizeAspectFill : .resizeAspect
        }

        /// The whole frame's place: the kept part fitted (or filling) and centred.
        private func pictureFrame() -> CGRect {
            let size = picture.playerLayer.player?.currentItem?.presentationSize ?? .zero
            guard let c = crop, c.count == 4, size.width > 0, size.height > 0, bounds.width > 0, bounds.height > 0 else { return bounds }
            let keepW = 1 - c[2] - c[3], keepH = 1 - c[0] - c[1]
            let cw = size.width * keepW, ch = size.height * keepH
            let s = fill ? max(bounds.width / cw, bounds.height / ch) : min(bounds.width / cw, bounds.height / ch)
            let fw = size.width * s, fh = size.height * s
            let cx = (c[2] + keepW / 2) * fw, cy = (c[0] + keepH / 2) * fh
            return CGRect(x: bounds.midX - cx, y: bounds.midY - cy, width: fw, height: fh)
        }
    }

    func makeUIView(context: Context) -> LayerView {
        let v = LayerView()
        v.picture.playerLayer.player = player
        v.fill = fill
        v.crop = crop
        session.layer = v.picture.playerLayer
        return v
    }

    func updateUIView(_ v: LayerView, context: Context) {
        if v.picture.playerLayer.player !== player {
            v.picture.playerLayer.player = player
            session.layer = v.picture.playerLayer
        }
        guard v.fill != fill || v.crop != crop else { return }
        v.fill = fill
        v.crop = crop
        v.setNeedsLayout()
        UIView.animate(withDuration: 0.3) { v.layoutIfNeeded() }
    }
}

/// AirPlay's own button.
struct AirPlayButton: UIViewRepresentable {
    func makeUIView(context: Context) -> AVRoutePickerView {
        let v = AVRoutePickerView()
        v.tintColor = .white
        v.activeTintColor = UIColor(red: 0.98, green: 0.72, blue: 0.28, alpha: 1)
        v.prioritizesVideoDevices = true
        return v
    }

    func updateUIView(_ v: AVRoutePickerView, context: Context) {}
}

private extension Double {
    var nanToZero: Double { isFinite ? self : 0 }
}
