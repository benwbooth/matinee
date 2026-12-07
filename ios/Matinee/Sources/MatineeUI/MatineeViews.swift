import AcornKit
import MatineeClient
import SwiftUI

/// The Matinee section: movies and TV from the home server, played here.
public struct MatineeView: View {
    @State private var model = MatineeModel()
    @Environment(\.subApp) private var subApp
    @State private var tab = 0
    @State private var paths: [[MatineeRoute]] = Array(repeating: [], count: 6)
    @AppStorage("matinee.libraryKind") private var libraryKind = "movie"

    public init() {}

    private var isOnScreen: Bool { subApp?.isActive ?? true }

    public var body: some View {
        Group {
            if model.signedIn {
                TabView(selection: $tab) {
                    Tab("Home", systemImage: "house.fill", value: 0) {
                        MatineeStack(path: $paths[0]) { MatineeHome() }
                    }
                    Tab("Discover", systemImage: "sparkles", value: 1) {
                        MatineeStack(path: $paths[1]) { MatineeDiscover() }
                    }
                    Tab("Library", systemImage: "film.stack", value: 2) {
                        MatineeStack(path: $paths[2]) { MatineeLibraryTab(kind: $libraryKind) }
                    }
                    // What's coming, one tap away (Ben asked). Five tabs fit
                    // with Search: More is behind the account button on Home.
                    Tab("Calendar", systemImage: "calendar", value: 5) {
                        MatineeStack(path: $paths[5]) { MatineeCalendar() }
                    }
                    Tab("Search", systemImage: "magnifyingglass", value: 3, role: .search) {
                        MatineeStack(path: $paths[3]) { MatineeSearch() }
                    }
                }
                .task {
                    #if DEBUG
                    // Simulator tests: `-matineeTestPlayFile ID` opens the player on that file.
                    let file = UserDefaults.standard.integer(forKey: "matineeTestPlayFile")
                    if file > 0, model.playing == nil { model.play(file: Int64(file), start: 600) }
                    #endif
                    await MatineeMe.shared.load(model)
                }
            } else {
                NavigationStack { MatineeSignIn() }
            }
        }
        .environment(model)
        .preferredColorScheme(.dark)
        .tint(Color(red: 0.98, green: 0.72, blue: 0.28))
        // Full screen the UIKit way, so it can turn to landscape.
        // Locked whenever left (MatineeLock): Acorn to the background or
        // another of its apps; Face ID on coming back.
        .onAppear { if isOnScreen { MatineeLock.arrive(model: model) } }
        .onChange(of: isOnScreen) { old, new in
            if old && !new { MatineeLock.leave(model: model, onScreen: false) }
            if !old && new { MatineeLock.arrive(model: model) }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didEnterBackgroundNotification)) { _ in
            MatineeLock.leave(model: model, onScreen: isOnScreen)
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.willEnterForegroundNotification)) { _ in
            if isOnScreen { MatineeLock.arrive(model: model) }
        }
        // Signing in is proof enough.
        .onChange(of: model.signedIn) { _, now in if now { MatineeLock.signedIn() } }
        .onChange(of: model.playing?.id) { _, _ in
            if let p = model.playing { MatineePlayerPresenter.present(p, model: model, subApp: subApp) }
        }
        .overlay(alignment: .bottom) {
            if let m = model.message {
                Text(m).font(.subheadline).padding(.horizontal, 14).padding(.vertical, 10)
                    .background(.thickMaterial, in: .capsule).padding(.bottom, 90)
                    .onTapGesture { model.message = nil }
                    .task { try? await Task.sleep(for: .seconds(4)); model.message = nil }
            }
        }
        .onAcornRoute { r in
            // acorn://matinee/<home|discover|movies|shows|sports|calendar|more|search>, title/<id>, play/<episode|title>/<id>
            let parts = r.split(separator: "/").map(String.init)
            switch parts.first {
            case "discover": tab = 1
            case "movies": libraryKind = "movie"; tab = 2
            case "shows": libraryKind = "series"; tab = 2
            case "sports": libraryKind = "sports"; tab = 2
            case "more": tab = 0; paths[0] = [.page(.more)]
            case "calendar": tab = 5
            case "search": tab = 3
            case "title": if parts.count > 1, let id = Int64(parts[1]) { tab = 0; paths[0] = [.title(id)] }
            case "play":
                // play/episode/<id> or play/title/<id>
                if parts.count > 2, let id = Int64(parts[2]) {
                    if parts[1] == "episode" { model.play(episode: id) } else { model.play(title: id) }
                }
            default: tab = 0
            }
        }
    }
}

/// Everything a tab's stack can push. Every push goes through the path:
/// mixing destination-closure links with value links makes SwiftUI rebuild
/// the closure-pushed page (the Calendar jumped back to today and never
/// opened the tapped title).
enum MatineeRoute: Hashable {
    case title(Int64)
    case page(MatineePage)
}

/// The More tab's places.
enum MatineePage: Hashable {
    case calendar, sports, history, requests, downloads, serverSettings, more
}

struct MatineeStack<Root: View>: View {
    @Binding var path: [MatineeRoute]
    @ViewBuilder var root: Root

    var body: some View {
        NavigationStack(path: $path) {
            root.navigationDestination(for: MatineeRoute.self) { r in
                switch r {
                case .title(let id): MatineeTitle(id: id)
                case .page(let page):
                    switch page {
                    case .calendar: MatineeCalendar()
                    case .sports: MatineeLibrary(kind: "sports", title: "Sports")
                    case .history: MatineeHistory()
                    case .requests: MatineeRequests()
                    case .downloads: MatineeDownloads()
                    case .serverSettings: MatineeServerSettings()
                    case .more: MatineeMore()
                    }
                }
            }
        }
    }
}

// MARK: sign-in

struct MatineeSignIn: View {
    @Environment(MatineeModel.self) private var model
    @Environment(\.subApp) private var subApp
    @State private var asked = false
    @State private var username = ""
    @State private var password = ""
    @State private var server = ""
    @State private var error: String?

    var body: some View {
        Form {
            Section {
                VStack(spacing: 8) {
                    Image(uiImage: SubAppID.matinee.icon).resizable().frame(width: 72, height: 72).clipShape(IconShape())
                    Text("Sign in to Matinee").font(.title2.bold())
                    Text("Movies and shows from your home server.").font(.subheadline).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity)
                .listRowBackground(Color.clear)
            }
            if model.savedLogin {
                Section {
                    SavedLoginButton(busy: model.busy) { unlock() }
                } footer: {
                    Button("Forget Saved Password", role: .destructive) { model.signOut(forget: true) }
                        .font(.footnote)
                }
            }
            Section {
                TextField("User name", text: $username)
                    .textContentType(.username).textInputAutocapitalization(.never).autocorrectionDisabled()
                SecureField("Password", text: $password).textContentType(.password).onSubmit(submit)
            } footer: {
                if let error { Text(error).foregroundStyle(.red) }
            }
            Section {
                Button(action: submit) {
                    Group { if model.busy { ProgressView() } else { Text("Sign In").bold() } }.frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent).controlSize(.large)
                .disabled(username.isEmpty || password.isEmpty || model.busy)
                .listRowBackground(Color.clear).listRowInsets(EdgeInsets())
            }
            Section {
                TextField("Server", text: $server)
                    .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
            } header: {
                Text("Server")
            } footer: {
                Text("Away from home, connect the VPN first.")
            }
        }
        .onAppear { if server.isEmpty { server = model.serverURL } }
        // Signed out with a saved sign-in: straight to Face ID (once; then the button).
        .task(id: subApp?.isActive ?? true) {
            guard subApp?.isActive ?? true, model.savedLogin, model.autoUnlock, !asked else { return }
            asked = true
            unlock()
        }
    }

    private func unlock() {
        Task { error = await model.unlock() }
    }

    private func submit() {
        Task { error = await model.signIn(username: username, password: password, server: server) }
    }
}

// MARK: pictures

/// A picture from the server (poster, still, photo), cropped to fill.
struct MatineeImage: View {
    @Environment(MatineeModel.self) private var model
    let src: String
    var width = 300

    @State private var image: UIImage?

    var body: some View {
        Color(white: 0.14)
            .overlay {
                if let image { Image(uiImage: image).resizable().scaledToFill().transition(.opacity) }
            }
            .clipped()
            .task(id: src) {
                guard let url = model.image(src, width: width) else { image = nil; return }
                let img = await model.loadImage(url)
                withAnimation(.easeOut(duration: 0.2)) { image = img }
            }
    }
}

/// A 2:3 poster with its title under it.
struct PosterCard: View {
    let card: J
    var width: CGFloat? = 118

    var body: some View {
        NavigationLink(value: MatineeRoute.title(card.titleId)) {
            VStack(alignment: .leading, spacing: 5) {
                MatineeImage(src: card.poster, width: 300)
                    .aspectRatio(2 / 3, contentMode: .fit)
                    .clipShape(.rect(cornerRadius: 8, style: .continuous))
                    .overlay(alignment: .topTrailing) {
                        if card["locked"].bool {
                            Image(systemName: "lock.fill").font(.caption2.bold()).padding(5)
                                .background(.ultraThinMaterial, in: .circle).padding(5)
                        } else if card["watched"].double >= 0.999 {
                            Image(systemName: "checkmark").font(.caption2.bold()).foregroundStyle(.black).padding(5)
                                .background(Color.accentColor, in: .circle).padding(5)
                        }
                    }
                    .overlay(alignment: .bottom) {
                        let w = card["watched"].double
                        if w > 0.01 && w < 0.999 {
                            ProgressBar(value: w).padding(6)
                        }
                    }
                Text(card.title).font(.caption.weight(.semibold)).lineLimit(1)
                Text(card.year).font(.caption2).foregroundStyle(.secondary)
            }
            .frame(width: width)
        }
        .buttonStyle(.plain)
    }
}

/// A wide still for "Continue watching" / "Up next": tap plays.
struct ContinueCard: View {
    @Environment(MatineeModel.self) private var model
    let card: J

    var body: some View {
        Button {
            let ep = card["episode_id"].isNull ? nil : Int64(card["episode_id"].int)
            if card["playable"].bool {
                model.play(title: ep == nil ? card.titleId : nil, episode: ep, name: card.title)
            }
        } label: {
            VStack(alignment: .leading, spacing: 6) {
                MatineeImage(src: card.fanart.isEmpty ? card.poster : card.fanart, width: 600)
                    .aspectRatio(16 / 9, contentMode: .fit)
                    .overlay(alignment: .bottomLeading) {
                        LinearGradient(colors: [.clear, .black.opacity(0.6)], startPoint: .center, endPoint: .bottom)
                    }
                    .overlay(alignment: .center) {
                        Image(systemName: "play.fill").font(.title2).foregroundStyle(.white)
                            .frame(width: 46, height: 46).background(.ultraThinMaterial, in: .circle)
                    }
                    .overlay(alignment: .bottom) {
                        let pos = card["position"].double
                        if pos > 0, card["watched"].double < 1 {
                            ProgressBar(value: min(1, max(0.03, fraction(pos)))).padding(8)
                        }
                    }
                    .clipShape(.rect(cornerRadius: 10, style: .continuous))
                Text(card.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                if !card["subtitle"].string.isEmpty {
                    Text(card["subtitle"].string).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            .frame(width: 260)
        }
        .buttonStyle(.plain)
        .contextMenu {
            NavigationLink(value: MatineeRoute.title(card.titleId)) { Label("Details", systemImage: "info.circle") }
        }
    }

    // The card has the position in seconds only; a typical runtime gives the bar.
    private func fraction(_ pos: Double) -> Double { pos / (card["kind"].string == "movie" ? 6600 : 2700) }
}

struct ProgressBar: View {
    let value: Double
    var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(.white.opacity(0.3))
                Capsule().fill(Color.accentColor).frame(width: g.size.width * value)
            }
        }
        .frame(height: 4)
    }
}

// MARK: home

struct MatineeHome: View {
    @Environment(MatineeModel.self) private var model
    @State private var rows: [J] = []
    @State private var failed = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 28) {
                if let hero = heroCard { MatineeHero(card: hero) }
                ForEach(rows, id: \.id) { row in
                    let items = row["items"].array
                    if !items.isEmpty {
                        VStack(alignment: .leading, spacing: 10) {
                            Text(row.title).font(.title3.bold()).padding(.horizontal)
                            ScrollView(.horizontal, showsIndicators: false) {
                                LazyHStack(alignment: .top, spacing: 12) {
                                    ForEach(items, id: \.id) { c in
                                        if ["continue", "next"].contains(row["key"].string) { ContinueCard(card: c) } else { PosterCard(card: c) }
                                    }
                                }
                                .padding(.horizontal)
                            }
                        }
                    }
                }
            }
            .padding(.bottom, 30)
        }
        .ignoresSafeArea(edges: rows.isEmpty ? [] : .top)
        .overlay {
            if rows.isEmpty {
                if failed {
                    ContentUnavailableView {
                        Label("Couldn't reach Matinee", systemImage: "wifi.exclamationmark")
                    } description: { Text("Away from home, connect the VPN.") } actions: {
                        Button("Try Again") { Task { await load() } }
                    }
                } else { ProgressView() }
            }
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                MatineeAccountMenu()
            }
        }
        .refreshable { await load() }
        .task(id: model.revision) { await load() }
    }

    /// The first thing to continue, else the newest addition.
    private var heroCard: J? {
        for key in ["continue", "next", "recent"] {
            if let row = rows.first(where: { $0["key"].string == key }), let c = row["items"].array.first(where: { !$0.fanart.isEmpty }) { return c }
        }
        return nil
    }

    private func load() async {
        if let r = await model.get("/api/library/home") { rows = r.array; failed = false } else if rows.isEmpty { failed = true }
    }
}

/// The big picture at the top of Home: the fanart, the title, Play and Info.
struct MatineeHero: View {
    @Environment(MatineeModel.self) private var model
    let card: J

    var body: some View {
        MatineeImage(src: card.fanart, width: 1200)
            .frame(height: 460)
            .overlay {
                LinearGradient(stops: [.init(color: .black.opacity(0.35), location: 0), .init(color: .clear, location: 0.25),
                                       .init(color: .clear, location: 0.5), .init(color: .black, location: 1)],
                               startPoint: .top, endPoint: .bottom)
            }
            .overlay(alignment: .bottom) {
                VStack(spacing: 10) {
                    Text(card.title).font(.largeTitle.bold()).multilineTextAlignment(.center).lineLimit(2)
                    if !card["subtitle"].string.isEmpty {
                        Text(card["subtitle"].string).font(.subheadline).foregroundStyle(.secondary)
                    }
                    HStack(spacing: 12) {
                        Button {
                            let ep = card["episode_id"].isNull ? nil : Int64(card["episode_id"].int)
                            model.play(title: ep == nil ? card.titleId : nil, episode: ep, name: card.title)
                        } label: {
                            Label(card["position"].double > 0 ? "Resume" : "Play", systemImage: "play.fill").frame(width: 120)
                        }
                        .buttonStyle(.borderedProminent).controlSize(.large).foregroundStyle(.black)
                        NavigationLink(value: MatineeRoute.title(card.titleId)) {
                            Label("Details", systemImage: "info.circle").frame(width: 120)
                        }
                        .buttonStyle(.bordered).controlSize(.large).tint(.white)
                    }
                }
                .padding(.horizontal)
                .padding(.bottom, 8)
            }
    }
}

// MARK: library

struct MatineeLibrary: View {
    @Environment(MatineeModel.self) private var model
    let kind: String
    let title: String
    @State private var items: [J] = []
    @State private var total = 0
    @AppStorage("matinee.sort") private var sort = "added"
    /// The sort is shared by Movies and Shows; movies have no episodes.
    private var effectiveSort: String { kind == "movie" && sort == "episode" ? "added" : sort }
    @State private var loading = false

    private let columns = [GridItem(.adaptive(minimum: 104), spacing: 12, alignment: .top)]

    var body: some View {
        ScrollView {
            LazyVGrid(columns: columns, spacing: 18) {
                ForEach(items, id: \.id) { c in
                    PosterCard(card: c, width: nil)
                        .onAppear { if c.id == items.last?.id { Task { await more() } } }
                }
            }
            .padding(.horizontal)
            if loading { ProgressView().padding() }
        }
        .navigationTitle(title)
        .overlay { if items.isEmpty && !loading { ContentUnavailableView("Nothing here yet", systemImage: "film.stack") } }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    Picker("Sort", selection: Binding(get: { effectiveSort }, set: { sort = $0 })) {
                        Text("Recently Added").tag("added")
                        if kind != "movie" { Text("Newest Episode").tag("episode") }
                        Text("Title").tag("title")
                        Text("Year").tag("year")
                        Text("Rating").tag("rating")
                    }
                } label: { Image(systemName: "arrow.up.arrow.down") }
            }
        }
        .refreshable { await reload() }
        .task(id: sort) { await reload() }
    }

    private func reload() async {
        items = []
        total = 0
        await more()
    }

    private func more() async {
        guard !loading, items.isEmpty || items.count < total else { return }
        loading = true
        defer { loading = false }
        if let page = await model.get("/api/library?kind=\(kind)&sort=\(effectiveSort)&on_disk=true&limit=60&offset=\(items.count)") {
            items += page["items"].array
            total = page["total"].int
        }
    }
}

/// One search for everything: what's in the library first, then any movie
/// or show anywhere (TMDB, as Discover lists them), which can be opened,
/// added or put on the watchlist from here.
struct MatineeSearch: View {
    @Environment(MatineeModel.self) private var model
    @State private var query = ""
    @State private var items: [J] = []
    @State private var everywhere: [J] = []
    @State private var searched = ""
    @State private var opened: Int64?
    @State private var patches: [String: [String: Any]] = [:]

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 26) {
                if !items.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("In your library").font(.title3.weight(.bold)).padding(.horizontal)
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 12, alignment: .top)], spacing: 18) {
                            ForEach(items, id: \.id) { PosterCard(card: $0, width: nil) }
                        }
                        .padding(.horizontal)
                    }
                }
                if !everywhere.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(items.isEmpty ? "Not in your library yet" : "Everywhere").font(.title3.weight(.bold))
                            Text("Tap to open, or Add to have Matinee get it.").font(.caption).foregroundStyle(.secondary)
                        }
                        .padding(.horizontal)
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 12, alignment: .top)], spacing: 18) {
                            // (Discover items have no id: by position, or all but one vanish.)
                            ForEach(Array(everywhere.enumerated()), id: \.offset) { _, it in DiscoverCardView(item: patched(it), act: act) }
                        }
                        .padding(.horizontal)
                    }
                }
            }
            .padding(.vertical)
        }
        .navigationTitle("Search")
        .searchable(text: $query, prompt: "Any movie or show")
        .navigationDestination(item: $opened) { MatineeTitle(id: $0) }
        .overlay {
            if items.isEmpty && everywhere.isEmpty {
                let q = query.trimmingCharacters(in: .whitespaces)
                if q.isEmpty {
                    ContentUnavailableView("Find a movie or show", systemImage: "magnifyingglass",
                                           description: Text("Searches your library and every movie and show there is."))
                } else if searched == q {
                    ContentUnavailableView.search(text: q)
                } else {
                    ProgressView()
                }
            }
        }
        .task(id: query) {
            let q = query.trimmingCharacters(in: .whitespaces)
            guard !q.isEmpty else { items = []; everywhere = []; searched = ""; return }
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            async let lib = model.get("/api/library?q=\(matineeQuery(q))&limit=60")
            async let any = anywhere(q)
            let (l, a) = await (lib, any)
            guard !Task.isCancelled else { return }
            items = l?["items"].array ?? []
            // Titles already shown from the library aren't repeated.
            let have = Set(items.map { $0["id"].int })
            everywhere = (a?.array ?? []).filter { $0["title_id"].isNull || !have.contains($0["title_id"].int) }
            searched = q
        }
    }

    /// TMDB (or Cinemeta) results; it needs at least two letters.
    private func anywhere(_ q: String) async -> J? {
        q.count >= 2 ? await model.get("/api/discover/search?q=\(matineeQuery(q))") : nil
    }

    private func patched(_ it: J) -> J {
        guard let p = patches[discoverKey(it)], var d = it.raw as? [String: Any] else { return it }
        for (k, v) in p { d[k] = v }
        return J(d)
    }

    private func act(_ it: J, _ action: DiscoverAction) {
        Task {
            switch action {
            case .open:
                if let id = await discoverOpen(it, model) { opened = id }
            case .add:
                if await discoverAdd(it, model) { patches[discoverKey(it), default: [:]]["status"] = "requested" }
            case .watchlist(let on):
                if await discoverWatch(it, on: on, model) { patches[discoverKey(it), default: [:]]["on_watchlist"] = on }
            }
        }
    }
}

// MARK: a title

struct MatineeTitle: View {
    @Environment(MatineeModel.self) private var model
    let id: Int64
    @State private var t: J?
    @State private var season = 1
    @State private var asked = false

    var body: some View {
        ScrollView {
            if let t {
                let card = t["card"]
                VStack(alignment: .leading, spacing: 18) {
                    header(card)
                    VStack(alignment: .leading, spacing: 14) {
                        playButton(t)
                        if !t["overview"].string.isEmpty {
                            Text(t["overview"].string).font(.subheadline).foregroundStyle(.secondary)
                        }
                        let genres = t["genres"].array.map(\.string)
                        if !genres.isEmpty {
                            Text(genres.joined(separator: " · ")).font(.caption).foregroundStyle(.tertiary)
                        }
                    }
                    .padding(.horizontal)
                    if card["kind"].string == "movie" && card["files"].int == 0 && !card["locked"].bool && !MatineeMe.shared.isKid {
                        MatineeStreams(titleId: id, episodeId: nil, name: card.title).padding(.horizontal)
                    }
                    if card["kind"].string != "movie" { episodes(t, titleId: id) }
                    cast(t)
                }
                .padding(.bottom, 30)
            }
        }
        .ignoresSafeArea(edges: .top)
        .overlay { if t == nil { ProgressView() } }
        .navigationBarTitleDisplayMode(.inline)
        .task(id: model.revision) { await load() }
    }

    private func load() async {
        guard let d = await model.get("/api/titles/\(id)") else { return }
        if t == nil {
            // Open at the season being watched (else the first real one).
            let eps = d["episodes"].array
            let current = eps.first { $0["position"].int > 0 && !$0["played"].bool } ?? eps.first { !$0["played"].bool && $0["season"].int > 0 }
            season = current?["season"].int ?? eps.first(where: { $0["season"].int > 0 })?["season"].int ?? 1
        }
        t = d
    }

    @ViewBuilder private func header(_ card: J) -> some View {
        ZStack(alignment: .bottomLeading) {
            MatineeImage(src: card.fanart.isEmpty ? card.poster : card.fanart, width: 1200)
                .frame(height: 300)
                .overlay {
                    LinearGradient(stops: [.init(color: .black.opacity(0.4), location: 0), .init(color: .clear, location: 0.3),
                                           .init(color: .black, location: 1)], startPoint: .top, endPoint: .bottom)
                }
            HStack(alignment: .bottom, spacing: 14) {
                MatineeImage(src: card.poster, width: 300)
                    .frame(width: 96, height: 144)
                    .clipShape(.rect(cornerRadius: 8, style: .continuous))
                    .shadow(radius: 10, y: 4)
                VStack(alignment: .leading, spacing: 4) {
                    Text(card.title).font(.title2.bold()).lineLimit(3)
                    Text(facts(card)).font(.caption).foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal)
            .offset(y: 40)
        }
        .padding(.bottom, 40)
    }

    private func facts(_ card: J) -> String {
        var f = [card.year, card["certification"].string]
        if let t, t["runtime"].int > 0 { f.append("\(t["runtime"].int) min") }
        if card["rating"].double > 0 { f.append(String(format: "★ %.1f", card["rating"].double)) }
        return f.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    @ViewBuilder private func playButton(_ t: J) -> some View {
        let card = t["card"]
        if card["locked"].bool {
            Label("Not allowed yet", systemImage: "lock.fill").font(.headline).foregroundStyle(.secondary)
        } else if card["files"].int > 0 {
            let movie = card["kind"].string == "movie"
            let resume = movie && t["position"].int > 0 && !t["played"].bool
            Button {
                model.play(title: id, name: card.title)
            } label: {
                Label(resume ? "Resume from \(clock(t["position"].double))" : (movie ? "Play" : "Play Next Episode"), systemImage: "play.fill")
                    .bold().frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent).controlSize(.large).foregroundStyle(.black)
        } else if MatineeMe.shared.isKid {
            Label("Not on the server yet", systemImage: "icloud.slash").font(.subheadline).foregroundStyle(.secondary)
        } else {
            VStack(alignment: .leading, spacing: 10) {
                Label("Not on the server yet: play a stream below, or have Matinee get it.", systemImage: "icloud.slash")
                    .font(.subheadline).foregroundStyle(.secondary)
                getIt(t)
            }
        }
    }

    /// Add (owner: Matinee finds and downloads it) or Request (asks the owner).
    @ViewBuilder private func getIt(_ t: J) -> some View {
        // Monitored: Matinee is already looking for it and downloads it.
        if t["monitored"].bool || asked {
            Label(MatineeMe.shared.isOwner ? "Matinee is getting it" : "Asked for", systemImage: "checkmark.circle").font(.subheadline.weight(.semibold))
        } else {
            Button {
                Task {
                    if await model.call("POST", "/api/requests", ["title_id": id]) != nil {
                        asked = true
                        model.message = MatineeMe.shared.isOwner ? "Matinee is looking for it." : "Asked for it."
                    }
                }
            } label: {
                Label(MatineeMe.shared.isOwner ? "Add: Matinee downloads it" : "Request it", systemImage: "plus.circle").frame(maxWidth: .infinity)
            }
            .buttonStyle(.bordered).controlSize(.large)
        }
    }

    @ViewBuilder private func episodes(_ t: J, titleId: Int64) -> some View {
        let all = t["episodes"].array
        let seasons = Array(Set(all.map { $0["season"].int })).sorted { ($0 == 0 ? 999 : $0) < ($1 == 0 ? 999 : $1) }
        if !all.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                Menu {
                    Picker("Season", selection: $season) {
                        ForEach(seasons, id: \.self) { s in Text(s == 0 ? "Specials" : "Season \(s)").tag(s) }
                    }
                } label: {
                    HStack(spacing: 4) {
                        Text(season == 0 ? "Specials" : "Season \(season)").font(.title3.bold())
                        Image(systemName: "chevron.down").font(.subheadline.bold())
                    }
                    .foregroundStyle(.primary)
                }
                .padding(.horizontal)
                ForEach(all.filter { $0["season"].int == season }, id: \.id) { e in
                    EpisodeRow(episode: e, poster: t["card"].fanart, titleId: titleId, show: t["card"].title)
                }
            }
        }
    }

    @ViewBuilder private func cast(_ t: J) -> some View {
        let people = Array(t["credits"].array.filter { $0["role"].string.lowercased() != "crew" }.prefix(20))
        if !people.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                Text("Cast").font(.title3.bold()).padding(.horizontal)
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(alignment: .top, spacing: 14) {
                        ForEach(people.indices, id: \.self) { i in
                            let p = people[i]
                            VStack(spacing: 4) {
                                MatineeImage(src: p["image"].string, width: 200)
                                    .frame(width: 72, height: 72).clipShape(.circle)
                                    .overlay { if p["image"].string.isEmpty { Image(systemName: "person.fill").foregroundStyle(.tertiary) } }
                                Text(p["name"].string).font(.caption.weight(.medium)).lineLimit(2).multilineTextAlignment(.center)
                                Text(p["character"].string).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                            }
                            .frame(width: 84)
                        }
                    }
                    .padding(.horizontal)
                }
            }
        }
    }
}

struct EpisodeRow: View {
    @Environment(MatineeModel.self) private var model
    let episode: J
    let poster: String
    var titleId: Int64 = 0
    var show: String = ""
    @State private var streams = false

    private var canStream: Bool { titleId > 0 && !MatineeMe.shared.isKid }

    var body: some View {
        let hasFile = !episode["file"].isNull && episode["file"]["present"].bool
        Button {
            if hasFile { model.play(episode: Int64(episode["id"].int), name: episode["name"].string) } else if canStream { streams = true }
        } label: {
            HStack(alignment: .top, spacing: 12) {
                ZStack {
                    MatineeImage(src: poster, width: 400).opacity(hasFile ? 1 : 0.35)
                    if hasFile {
                        Image(systemName: episode["played"].bool ? "checkmark" : "play.fill").font(.subheadline.bold())
                            .foregroundStyle(.white).frame(width: 30, height: 30).background(.ultraThinMaterial, in: .circle)
                    }
                }
                .frame(width: 132, height: 74)
                .overlay(alignment: .bottom) {
                    let pos = episode["position"].double, len = episode["runtime"].double * 60
                    if pos > 0, len > 0, !episode["played"].bool { ProgressBar(value: min(1, pos / len)).padding(5) }
                }
                .clipShape(.rect(cornerRadius: 8, style: .continuous))
                VStack(alignment: .leading, spacing: 3) {
                    Text("\(episode["number"].int). \(episode["name"].string)").font(.subheadline.weight(.semibold)).lineLimit(2)
                    let meta = [episode["runtime"].int > 0 ? "\(episode["runtime"].int) min" : "", episode["air_date"].string, hasFile ? "" : canStream ? "Not on the server · tap for streams" : "Not on the server"]
                    Text(meta.filter { !$0.isEmpty }.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary)
                    if !episode["overview"].string.isEmpty {
                        Text(episode["overview"].string).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(!hasFile && !canStream)
        .sheet(isPresented: $streams) {
            let code = String(format: "S%02dE%02d", episode["season"].int, episode["number"].int)
            NavigationStack {
                ScrollView {
                    MatineeStreams(titleId: titleId, episodeId: Int64(episode["id"].int), name: "\(show) \(code)").padding()
                }
                .navigationTitle("\(code) · \(episode["name"].string)")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { streams = false } } }
            }
        }
    }
}

/// The streams for a movie or an episode that isn't on the server, as the
/// desktop lists them (GET /api/sources, asked again every 1.5 s until the
/// search is done): "Instant" ones Premiumize already has first, then the
/// best. Tap one to play it: Premiumize streams it, or qBittorrent fetches
/// it in order while it plays.
struct MatineeStreams: View {
    @Environment(MatineeModel.self) private var model
    let titleId: Int64
    let episodeId: Int64?
    let name: String
    @State private var reply: J?
    @State private var failed = ""
    @State private var instantOnly = false
    /// Also the ones over the phone's size limit (Server Settings › Streaming).
    @State private var showBig = false

    private var done: Bool { reply?["done"].bool ?? false }
    private var sources: [J] { (reply?["sources"].array ?? []).filter { !instantOnly || $0["cached"].bool } }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Text("Streams").font(.title3.bold())
                if !done && failed.isEmpty { ProgressView().controlSize(.small) }
                Spacer()
                if reply != nil {
                    Text("\(sources.count)\(done ? "" : " so far")").font(.subheadline).foregroundStyle(.secondary)
                }
            }
            Toggle("Instant only", isOn: $instantOnly).font(.subheadline)
            if let r = reply, r["hidden"].int > 0 || showBig {
                Toggle(showBig ? "Showing bigger ones" : "Show \(r["hidden"].int) over \(r["max_gb"].int) GB", isOn: $showBig).font(.subheadline)
            }
            Text("Instant: Premiumize already has it, so it starts at once. Others start once enough has downloaded; more seeders means faster. Your preferred quality comes first; very big copies are hidden (Server Settings › Streaming).")
                .font(.caption).foregroundStyle(.secondary)
            if !failed.isEmpty {
                Label(failed, systemImage: "exclamationmark.triangle").font(.subheadline).foregroundStyle(.red)
            } else if done && sources.isEmpty {
                Text(instantOnly ? "None are instant. Turn off Instant only to see the rest." : "No streams found. Try again later, or Add it so Matinee keeps looking.")
                    .font(.subheadline).foregroundStyle(.secondary)
            }
            ForEach(Array(sources.prefix(60).enumerated()), id: \.offset) { _, s in row(s) }
        }
        .task(id: "\(titleId)-\(episodeId ?? 0)-\(showBig)") {
            reply = nil
            failed = ""
            while !Task.isCancelled {
                let q = episodeId.map { "episode_id=\($0)" } ?? "title_id=\(titleId)"
                if let r = await model.get("/api/sources?\(q)&device=phone\(showBig ? "&all=true" : "")") {
                    reply = r
                    if r["done"].bool { break }
                } else if reply == nil {
                    failed = "Couldn't search for streams."
                    break
                }
                try? await Task.sleep(for: .milliseconds(1500))
            }
        }
    }

    private func quality(_ s: J) -> String {
        let r = s["resolution"].int
        let res = r >= 2160 ? "4K" : r >= 1080 ? "1080p" : r >= 720 ? "720p" : r > 0 ? "\(r)p" : ""
        return ([res] + s["hdr"].array.map(\.string) + [s["source"].string, s["codec"].string, s["audio"].string]).filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private func row(_ s: J) -> some View {
        Button { play(s) } label: {
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: s["cached"].bool ? "bolt.fill" : "arrow.down.circle")
                    .foregroundStyle(s["cached"].bool ? Color.yellow : Color.secondary)
                    .frame(width: 22)
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        if s["cached"].bool {
                            Text("INSTANT").font(.system(size: 9, weight: .black)).foregroundStyle(.black)
                                .padding(.horizontal, 5).padding(.vertical, 2).background(Color.yellow, in: .capsule)
                        }
                        Text(quality(s).isEmpty ? "Unknown quality" : quality(s)).font(.subheadline.weight(.semibold))
                    }
                    Text(s["title"].string).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                    let size = s["size"].double
                    let meta = [size > 0 ? ByteCountFormatter.string(fromByteCount: Int64(size), countStyle: .file) : "",
                                s["seeders"].isNull ? "" : "\(s["seeders"].int) seeders", s["indexer"].string]
                    Text(meta.filter { !$0.isEmpty }.joined(separator: " · ")).font(.caption2).foregroundStyle(.tertiary)
                }
                Spacer(minLength: 0)
                Image(systemName: "play.fill").font(.caption).foregroundStyle(.secondary).padding(.top, 2)
            }
            .padding(10)
            .background(Color(white: 0.12), in: .rect(cornerRadius: 10))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }

    private func play(_ s: J) {
        let src = PlaySource(title: s["title"].string,
                             magnet: s["magnet"].isNull ? nil : s["magnet"].string,
                             download: s["download"].isNull ? nil : s["download"].string,
                             infohash: s["infohash"].isNull ? nil : s["infohash"].string,
                             indexerId: Int64(s["indexer_id"].int))
        model.playing = MatineePlay(target: PlayTarget(titleId: titleId, episodeId: episodeId, fileId: nil, start: nil, audio: nil, maxHeight: 1080,
                                                       burnSubtitle: nil, source: src, incognito: false, debridOnly: false),
                                    name: name)
    }
}

func clock(_ s: Double) -> String {
    let t = Int(s.isFinite ? s : 0)
    return t >= 3600 ? String(format: "%d:%02d:%02d", t / 3600, t / 60 % 60, t % 60) : String(format: "%d:%02d", t / 60, t % 60)
}
