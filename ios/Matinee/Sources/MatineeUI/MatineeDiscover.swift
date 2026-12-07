import AcornKit
import MatineeClient
import SwiftUI

/// Discover: rows of what's trending, popular, coming soon and top rated
/// (in the library or not), genres across the top, a search over every
/// movie and show, and "See All" for a whole row with a genre filter.
/// Titles not in the library are put in the catalog (nothing downloads) so
/// their page opens; Add (owner) or Request asks for them.
struct MatineeDiscover: View {
    @Environment(MatineeModel.self) private var model
    @AppStorage("matinee.discover.releasedOnly") private var releasedOnly = true
    @AppStorage("matinee.discover.videoOnly") private var videoOnly = false
    @State private var rows: [J]?
    @State private var genres: [String] = []
    @State private var opened: Int64?
    /// Changes made here (requested, watchlist) by "kind|name|year".
    @State private var patches: [String: [String: Any]] = [:]

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 26) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        DiscoverFilterPill(label: "Released only", on: $releasedOnly)
                        DiscoverFilterPill(label: "On video only", on: $videoOnly)
                        if !genres.isEmpty {
                            Divider().frame(height: 18).padding(.horizontal, 2)
                            ForEach(genres, id: \.self) { g in
                                NavigationLink {
                                    DiscoverBrowse(key: "popular_movies", title: g, genre: g, genres: genres, byGenre: true)
                                } label: {
                                    Text(g).font(.subheadline.weight(.semibold)).padding(.horizontal, 14).padding(.vertical, 8)
                                        .background(Color(white: 0.17), in: .capsule)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                    .padding(.horizontal)
                }
                ForEach(rows ?? [], id: \.id) { row in
                    DiscoverRowView(title: row.title, items: row["items"].array, patches: patches, act: act) {
                        NavigationLink {
                            DiscoverBrowse(key: row["key"].string, title: row.title, genre: "", genres: genres, byGenre: false)
                        } label: {
                            Text("See All").font(.subheadline)
                        }
                    }
                }
            }
            .padding(.vertical)
        }
        .navigationTitle("Discover")
        // Searching is the Search tab's (library and everywhere at once).
        .overlay {
            if rows == nil { ProgressView() }
        }
        .navigationDestination(item: $opened) { MatineeTitle(id: $0) }
        .refreshable { await load() }
        .task { if rows == nil { await load() } }
        // Erotica (the last row and the last genre) is only there while
        // Incognito is on: the server decides, so ask again when it switches.
        .onChange(of: MatineeMe.shared.incognito) { Task { await load() } }
        .onChange(of: releasedOnly) { Task { await load() } }
        .onChange(of: videoOnly) { Task { await load() } }
    }

    private func load() async {
        async let r = model.get("/api/discover?video=\(videoOnly)&released=\(releasedOnly)")
        async let g = model.get("/api/discover/genres")
        rows = await r?.array ?? []
        if let g = await g { genres = g.array.map(\.string) }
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

enum DiscoverAction { case open, add, watchlist(Bool) }

func discoverKey(_ it: J) -> String { "\(it["kind"].string)|\(it["name"].string)|\(it.year)" }

/// The library id for a Discover title, putting it in the catalog first
/// (unmonitored: nothing downloads) when it isn't there yet.
@MainActor
func discoverOpen(_ it: J, _ model: MatineeModel) async -> Int64? {
    if !it["title_id"].isNull, it["title_id"].int > 0 { return Int64(it["title_id"].int) }
    if MatineeMe.shared.isKid { model.message = "Ask a grown-up for this one."; return nil }
    let r = await model.call("POST", "/api/discover/open", discoverIds(it))
    guard let r, r.int > 0 else { return nil }
    return Int64(r.int)
}

@MainActor
func discoverAdd(_ it: J, _ model: MatineeModel) async -> Bool {
    var req = discoverIds(it)
    req["name"] = it["name"].string
    if !it["year"].isNull { req["year"] = it["year"].int }
    if !it["poster"].isNull { req["poster"] = it["poster"].string }
    req["overview"] = it["overview"].string
    if !it["title_id"].isNull { req["title_id"] = it["title_id"].int }
    guard await model.call("POST", "/api/requests", req) != nil else { return false }
    model.message = MatineeMe.shared.isOwner ? "Added \(it["name"].string): Matinee is looking for it." : "Asked for \(it["name"].string)."
    return true
}

@MainActor
func discoverWatch(_ it: J, on: Bool, _ model: MatineeModel) async -> Bool {
    if !on {
        guard !it["title_id"].isNull else { return false }
        return await model.call("DELETE", "/api/watchlist/title/\(it["title_id"].int)") != nil
    }
    var entry = discoverIds(it)
    entry["name"] = it["name"].string
    if !it["year"].isNull { entry["year"] = it["year"].int }
    if !it["poster"].isNull { entry["poster"] = it["poster"].string }
    if !it["title_id"].isNull { entry["title_id"] = it["title_id"].int }
    return await model.call("POST", "/api/watchlist", entry) != nil
}

private func discoverIds(_ it: J) -> [String: Any] {
    var d: [String: Any] = ["kind": it["kind"].string]
    if !it["tmdb_id"].isNull { d["tmdb_id"] = it["tmdb_id"].int }
    if !it["tvdb_id"].isNull { d["tvdb_id"] = it["tvdb_id"].int }
    if !it["imdb_id"].isNull { d["imdb_id"] = it["imdb_id"].string }
    return d
}

/// One row: a title (and "See All"), posters across.
struct DiscoverRowView<Trailing: View>: View {
    let title: String
    let items: [J]
    let patches: [String: [String: Any]]
    let act: (J, DiscoverAction) -> Void
    @ViewBuilder var trailing: Trailing

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text(title).font(.title3.bold())
                Spacer()
                trailing
            }
            .padding(.horizontal)
            ScrollView(.horizontal, showsIndicators: false) {
                LazyHStack(alignment: .top, spacing: 12) {
                    ForEach(Array(items.enumerated()), id: \.offset) { _, it in
                        DiscoverCardView(item: patched(it), act: act).frame(width: 118)
                    }
                }
                .padding(.horizontal)
            }
        }
    }

    private func patched(_ it: J) -> J {
        guard let p = patches[discoverKey(it)], var d = it.raw as? [String: Any] else { return it }
        for (k, v) in p { d[k] = v }
        return J(d)
    }
}

extension DiscoverRowView where Trailing == EmptyView {
    init(title: String, items: [J], patches: [String: [String: Any]], act: @escaping (J, DiscoverAction) -> Void) {
        self.init(title: title, items: items, patches: patches, act: act) { EmptyView() }
    }
}

/// A Discover poster: its kind (MOVIE / SERIES), whether it's in the
/// library, and the rating. Tap opens it; hold for what it's about and
/// Add / Request / watchlist.
struct DiscoverCardView: View {
    let item: J
    let act: (J, DiscoverAction) -> Void
    private var me: MatineeMe { .shared }

    private var status: String { item["status"].string }
    private var canAdd: Bool { (status.isEmpty || status == "none") && !me.isKid }

    var body: some View {
        Button { act(item, .open) } label: {
            VStack(alignment: .leading, spacing: 5) {
                poster
                Text(item["name"].string).font(.caption.weight(.semibold)).lineLimit(2)
                Text(item.year).font(.caption2).foregroundStyle(.secondary)
            }
        }
        .buttonStyle(.plain)
        .contextMenu {
            Button { act(item, .open) } label: { Label("Details", systemImage: "info.circle") }
            if canAdd {
                Button { act(item, .add) } label: {
                    Label(me.isOwner ? "Add (Matinee finds and downloads it)" : "Request (ask for it to be added)", systemImage: "plus.circle")
                }
            }
            Button { act(item, .watchlist(!item["on_watchlist"].bool)) } label: {
                Label(item["on_watchlist"].bool ? "Remove from Watchlist" : "Add to Watchlist", systemImage: item["on_watchlist"].bool ? "star.slash" : "star")
            }
        } preview: {
            VStack(alignment: .leading, spacing: 8) {
                Text(item["name"].string).font(.headline)
                Text([item.year, kindText, item["on_video"].bool ? "On video" : "", statusText].filter { !$0.isEmpty }.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary)
                if !item["overview"].string.isEmpty { Text(item["overview"].string).font(.subheadline) }
            }
            .padding()
            .frame(width: 320, alignment: .leading)
        }
    }

    private var kindText: String { item["kind"].string == "movie" ? "Movie" : "Series" }
    private var statusText: String {
        ["available": "In the library", "partial": "Partly in the library", "pending": "Asked for", "requested": "On its way", "blocked": "Blocked"][status] ?? ""
    }

    private var poster: some View {
        MatineeImage(src: item["poster"].string, width: 300)
            .aspectRatio(2 / 3, contentMode: .fit)
            .overlay {
                if item["poster"].string.isEmpty {
                    Text(item["name"].string).font(.caption).foregroundStyle(.secondary).multilineTextAlignment(.center).padding(8)
                }
            }
            .clipShape(.rect(cornerRadius: 8, style: .continuous))
            .overlay(alignment: .topLeading) {
                Text(item["kind"].string == "movie" ? "MOVIE" : "SERIES")
                    .font(.system(size: 8.5, weight: .black)).tracking(0.6).foregroundStyle(.white)
                    .padding(.horizontal, 6).padding(.vertical, 3)
                    .background(item["kind"].string == "movie" ? Color(red: 0.15, green: 0.39, blue: 0.92) : Color(red: 0.49, green: 0.23, blue: 0.93), in: .capsule)
                    .padding(5)
            }
            .overlay(alignment: .topTrailing) {
                if !status.isEmpty && status != "none" {
                    let ok = status == "available" || status == "partial"
                    Image(systemName: ok ? "checkmark" : status == "blocked" ? "nosign" : "circle.fill")
                        .font(.system(size: ok ? 9 : 6, weight: .bold)).foregroundStyle(.white)
                        .frame(width: 18, height: 18)
                        .background(ok ? Color.green : status == "blocked" ? Color.red : Color.blue, in: .circle)
                        .padding(5)
                        .accessibilityLabel(statusText)
                }
            }
            .overlay(alignment: .bottomLeading) {
                if item["on_video"].bool {
                    Text("ON VIDEO")
                        .font(.system(size: 8.5, weight: .black)).tracking(0.6).foregroundStyle(.white)
                        .padding(.horizontal, 6).padding(.vertical, 3)
                        .background(Color(red: 0.05, green: 0.58, blue: 0.53, opacity: 0.95), in: .capsule)
                        .padding(5)
                }
            }
            .overlay(alignment: .bottomTrailing) {
                if item["rating"].double > 0 {
                    Text(String(format: "★ %.1f", item["rating"].double)).font(.caption2.bold())
                        .foregroundStyle(Color(red: 1, green: 0.82, blue: 0.48))
                        .padding(.horizontal, 5).padding(.vertical, 2)
                        .background(.black.opacity(0.7), in: .capsule).padding(5)
                }
            }
    }
}

/// A toggleable filter chip for Discover ("Released only", "On video only").
private struct DiscoverFilterPill: View {
    let label: String
    @Binding var on: Bool

    var body: some View {
        Button { on.toggle() } label: {
            HStack(spacing: 5) {
                if on { Image(systemName: "checkmark").font(.caption2.weight(.bold)) }
                Text(label).font(.subheadline.weight(.semibold))
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            .foregroundStyle(on ? Color.black : Color.white)
            .background(on ? Color.accentColor : Color(white: 0.17), in: .capsule)
        }
        .buttonStyle(.plain)
    }
}

/// A whole row (or a genre's popular titles) as a grid, with a genre filter.
struct DiscoverBrowse: View {
    @Environment(MatineeModel.self) private var model
    @AppStorage("matinee.discover.releasedOnly") private var releasedOnly = true
    @AppStorage("matinee.discover.videoOnly") private var videoOnly = false
    @State var key: String
    let title: String
    @State var genre: String
    let genres: [String]
    /// Opened from the genre bar: Movies / Shows switch, not a genre filter.
    let byGenre: Bool

    @State private var items: [J] = []
    @State private var page = 1
    @State private var done = false
    @State private var loading = false
    @State private var opened: Int64?
    @State private var patches: [String: [String: Any]] = [:]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 10) {
                if byGenre {
                    Picker("Kind", selection: $key) {
                        Text("Movies").tag("popular_movies")
                        Text("Shows").tag("popular_series")
                    }
                    .pickerStyle(.segmented).padding(.horizontal)
                }
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        DiscoverFilterPill(label: "Released only", on: $releasedOnly)
                        DiscoverFilterPill(label: "On video only", on: $videoOnly)
                        if !byGenre && !genres.isEmpty {
                            Divider().frame(height: 18).padding(.horizontal, 2)
                            ForEach([""] + genres, id: \.self) { g in
                                Button { genre = g } label: {
                                    Text(g.isEmpty ? "All" : g).font(.subheadline.weight(.medium))
                                        .padding(.horizontal, 12).padding(.vertical, 7)
                                        .foregroundStyle(genre == g ? Color.black : Color.white)
                                        .background(genre == g ? Color.accentColor : Color(white: 0.17), in: .capsule)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                    .padding(.horizontal)
                }
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 12, alignment: .top)], spacing: 18) {
                ForEach(Array(items.enumerated()), id: \.offset) { i, it in
                    DiscoverCardView(item: patched(it), act: act)
                        .onAppear { if i >= items.count - 6 { Task { await more() } } }
                }
            }
            .padding()
            if loading { ProgressView().padding() }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .navigationDestination(item: $opened) { MatineeTitle(id: $0) }
        .overlay { if items.isEmpty && done { ContentUnavailableView("Nothing here", systemImage: "sparkles") } }
        .task(id: "\(key)|\(genre)|\(releasedOnly)|\(videoOnly)") {
            items = []; page = 1; done = false
            await more()
        }
    }

    private func more() async {
        guard !loading, !done else { return }
        loading = true
        defer { loading = false }
        let k = key, g = genre, rOnly = releasedOnly, vOnly = videoOnly
        guard let r = await model.get("/api/discover/row/\(k)?page=\(page)&genre=\(matineeQuery(g))&video=\(vOnly)&released=\(rOnly)") else { done = true; return }
        guard k == key, g == genre, rOnly == releasedOnly, vOnly == videoOnly else { return }
        let seen = Set(items.map(discoverKey))
        let fresh = r.array.filter { !seen.contains(discoverKey($0)) }
        if fresh.isEmpty { done = true }
        items += fresh
        page += 1
    }

    private func patched(_ it: J) -> J {
        guard let p = patches[discoverKey(it)], var d = it.raw as? [String: Any] else { return it }
        for (k, v) in p { d[k] = v }
        return J(d)
    }

    private func act(_ it: J, _ action: DiscoverAction) {
        Task {
            switch action {
            case .open: if let id = await discoverOpen(it, model) { opened = id }
            case .add: if await discoverAdd(it, model) { patches[discoverKey(it), default: [:]]["status"] = "requested" }
            case .watchlist(let on): if await discoverWatch(it, on: on, model) { patches[discoverKey(it), default: [:]]["on_watchlist"] = on }
            }
        }
    }
}
