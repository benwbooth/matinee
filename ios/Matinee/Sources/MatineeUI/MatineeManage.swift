import AcornKit
import MatineeClient
import SwiftUI

// History, Requests and Downloads, as the desktop app has them.

// MARK: history

/// What you watched, newest first, by day. Swipe to remove one, or clear it
/// all (owners and adults); either also empties Continue Watching for it.
/// Watched marks stay. Incognito plays never show here.
struct MatineeHistory: View {
    @Environment(MatineeModel.self) private var model
    @State private var list: [J]?
    @State private var confirmClear = false
    private var me: MatineeMe { .shared }

    var body: some View {
        List {
            Section {
            } footer: {
                Text(me.incognito ? "Incognito is on: nothing you watch now is added." : "What you watched, newest first.")
                    .foregroundStyle(me.incognito ? Color(red: 1, green: 0.7, blue: 0.74) : Color.secondary)
            }
            ForEach(days, id: \.0) { day, items in
                Section(day) {
                    ForEach(items, id: \.id) { p in row(p) }
                }
            }
        }
        .navigationTitle("History")
        .overlay {
            if list == nil { ProgressView() } else if list?.isEmpty == true { ContentUnavailableView("Nothing in your history", systemImage: "clock") }
        }
        .toolbar {
            if me.isGrownUp, list?.isEmpty == false {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Clear", role: .destructive) { confirmClear = true }
                }
            }
        }
        .confirmationDialog("Clear your history?", isPresented: $confirmClear, titleVisibility: .visible) {
            Button("Clear History", role: .destructive) {
                Task { if await model.call("DELETE", "/api/me/history") != nil { list = []; model.message = "History cleared." } }
            }
        } message: {
            Text("Everything here goes, and Continue Watching is emptied. What you've marked as watched stays. This can't be undone.")
        }
        .refreshable { await load() }
        .task { await load() }
    }

    private func load() async {
        if let r = await model.get("/api/me/history") { list = r.array } else if list == nil { list = [] }
    }

    @ViewBuilder private func row(_ p: J) -> some View {
        let label = HStack(spacing: 12) {
            MatineeThumb(src: p["poster"].string)
            VStack(alignment: .leading, spacing: 3) {
                Text(p.title.isEmpty ? "Something no longer in the library" : p.title).font(.subheadline.weight(.semibold))
                if !p["episode"].string.isEmpty { Text(p["episode"].string).font(.caption).foregroundStyle(.secondary) }
                Text(meta(p)).font(.caption2).foregroundStyle(.tertiary)
            }
        }
        Group {
            if p["title_id"].int > 0 {
                NavigationLink(value: MatineeRoute.title(Int64(p["title_id"].int))) { label }
            } else { label }
        }
        .swipeActions {
            if me.isGrownUp {
                Button("Remove", role: .destructive) {
                    Task {
                        if await model.call("DELETE", "/api/me/history/\(p["id"].int)") != nil {
                            list?.removeAll { $0["id"].int == p["id"].int }
                            model.message = "Removed \(p.title) from your history."
                        }
                    }
                }
            }
        }
    }

    private func meta(_ p: J) -> String {
        let t = parseDate(p["last_seen"].string)?.formatted(date: .omitted, time: .shortened) ?? ""
        return [t, p["device"].string, p["position"].double > 0 ? "up to " + clock(p["position"].double) : ""]
            .filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private var days: [(String, [J])] {
        var out: [(String, [J])] = []
        for p in list ?? [] {
            let d = dayLabel(p["last_seen"].string)
            if out.last?.0 == d { out[out.count - 1].1.append(p) } else { out.append((d, [p])) }
        }
        return out
    }

    private func dayLabel(_ s: String) -> String {
        guard let d = parseDate(s) else { return "Earlier" }
        let cal = Calendar.current
        if cal.isDateInToday(d) { return "Today" }
        if cal.isDateInYesterday(d) { return "Yesterday" }
        let days = cal.dateComponents([.day], from: cal.startOfDay(for: d), to: cal.startOfDay(for: Date())).day ?? 99
        if days < 7 { return d.formatted(.dateTime.weekday(.wide)) }
        return cal.isDate(d, equalTo: Date(), toGranularity: .year)
            ? d.formatted(.dateTime.weekday(.wide).month(.wide).day()) : d.formatted(.dateTime.month(.wide).day().year())
    }
}

func parseDate(_ s: String) -> Date? {
    let f = ISO8601DateFormatter()
    if let d = f.date(from: s) { return d }
    f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    if let d = f.date(from: s) { return d }
    // "2026-12-02 19:07:00" (SQLite, UTC)
    let g = DateFormatter()
    g.dateFormat = "yyyy-MM-dd HH:mm:ss"
    g.timeZone = TimeZone(identifier: "UTC")
    return g.date(from: String(s.prefix(19)))
}

// MARK: requests

/// What family members asked for, waiting ones first. The owner approves
/// (and downloads) or denies; everyone else sees their own.
struct MatineeRequests: View {
    @Environment(MatineeModel.self) private var model
    @State private var list: [J]?
    @State private var scope = "all"
    private var me: MatineeMe { .shared }

    var body: some View {
        List {
            if me.isOwner {
                Picker("Show", selection: $scope) {
                    Text("Everyone's").tag("all")
                    Text("Waiting").tag("pending")
                }
                .pickerStyle(.segmented)
                .listRowBackground(Color.clear)
                .listRowInsets(EdgeInsets())
            }
            ForEach(list ?? [], id: \.id) { q in row(q) }
        }
        .navigationTitle("Requests")
        .overlay {
            if list == nil { ProgressView() } else if list?.isEmpty == true {
                ContentUnavailableView(scope == "pending" ? "Nothing waiting" : "No requests yet", systemImage: "tray",
                                       description: Text(me.isOwner ? "When someone asks for a movie or show, it shows here for you to approve." : "Ask for a movie or show from Discover: hold its poster and choose Request."))
            }
        }
        .refreshable { await load() }
        .task(id: scope) { await load() }
    }

    private func load() async {
        if let r = await model.get("/api/requests?scope=\(me.isOwner ? scope : "mine")") { list = r.array } else if list == nil { list = [] }
    }

    private func row(_ q: J) -> some View {
        HStack(alignment: .top, spacing: 12) {
            MatineeThumb(src: q["poster"].string, width: 52)
            VStack(alignment: .leading, spacing: 4) {
                Text(q["name"].string + (q["year"].int > 0 ? " (\(q["year"].int))" : "")).font(.subheadline.weight(.semibold))
                Text(meta(q)).font(.caption).foregroundStyle(.secondary)
                if !q["note"].string.isEmpty { Text("“\(q["note"].string)”").font(.caption).italic().foregroundStyle(.secondary) }
                Text(statusText(q["status"].string) + (q["reason"].string.isEmpty ? "" : ": " + q["reason"].string))
                    .font(.caption.bold()).foregroundStyle(statusColor(q["status"].string))
                if me.isOwner && q["status"].string == "pending" {
                    HStack {
                        Button("Approve") { decide(q, true) }.buttonStyle(.borderedProminent).foregroundStyle(.black)
                        Button("Deny") { decide(q, false) }.buttonStyle(.bordered)
                    }
                    .controlSize(.small)
                    .padding(.top, 4)
                    Text(q["for_kid"].bool ? "Approve lets them watch it (and downloads it)." : "Approve downloads it.")
                        .font(.caption2).foregroundStyle(.tertiary)
                }
            }
        }
        .padding(.vertical, 4)
    }

    private func meta(_ q: J) -> String {
        let seasons = q["seasons"].array.map(\.string)
        let date = parseDate(q["created_at"].string)?.formatted(.dateTime.day().month(.abbreviated)) ?? ""
        return [q["user_name"].string, q["kind"].string == "movie" ? "Movie" : "Show",
                seasons.isEmpty ? "" : "Seasons " + seasons.joined(separator: ", "), date]
            .filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private func decide(_ q: J, _ approve: Bool) {
        Task {
            if await model.call("POST", "/api/requests/\(q["id"].int)/\(approve ? "approve" : "deny")", ["follow": true, "reason": ""]) != nil {
                model.message = (approve ? "Approved " : "Denied ") + q["name"].string + "."
                await load()
            }
        }
    }

    private func statusText(_ s: String) -> String {
        ["pending": "Waiting", "approved": "Approved", "denied": "Denied", "available": "Available", "failed": "Couldn't get it"][s] ?? s
    }

    private func statusColor(_ s: String) -> Color {
        switch s {
        case "pending": return .blue
        case "available": return .green
        case "denied", "failed": return .red
        default: return .secondary
        }
    }
}

// MARK: downloads

/// Is torrent traffic protected? (GET /api/health/vpn, owner only.) A
/// colored dot and a short headline; tap for the plain-words explanation and
/// each fact behind it.
struct MatineeTorrentVPN: View {
    let vpn: J
    @State private var open = false

    private var tone: Color {
        switch vpn["level"].string {
        case "info": .green
        case "warning": .orange
        default: .red
        }
    }

    var body: some View {
        Section {
            DisclosureGroup(isExpanded: $open) {
                Text(vpn["explanation"].string).font(.subheadline)
                fact("VPN", vpn["vpn_up"].bool
                     ? "Connected" + (vpn["region"].string.isEmpty ? "" : " to " + vpn["region"].string)
                     : vpn["vpn_state"].string.capitalized)
                if !vpn["exit_ip"].string.isEmpty {
                    let place = [vpn["exit_city"].string, vpn["exit_country"].string].filter { !$0.isEmpty }.joined(separator: ", ")
                    fact("Internet sees", vpn["exit_ip"].string + (place.isEmpty ? "" : " (\(place))"))
                }
                if !vpn["ip_differs_from_home"].isNull {
                    fact("Home address hidden", vpn["ip_differs_from_home"].bool ? "Yes" : "No!")
                }
                fact("Kill switch", vpn["kill_switch"].bool ? "On" : "Not confirmed")
                fact("qBittorrent uses VPN only", vpn["bound_to_vpn"].bool ? "Yes" : "No")
                fact("Forwarded port", vpn["forwarded_port"].isNull ? "None" : vpn["forwarded_port"].string)
                fact("qBittorrent listens on", vpn["listen_port"].isNull ? "Unknown" : vpn["listen_port"].string + (vpn["port_matches"].bool ? " (matches)" : " (doesn't match)"))
                fact("Others can connect in", vpn["connectable"].bool ? "Yes" : "No" + (vpn["qbit_status"].string.isEmpty ? "" : " (\(vpn["qbit_status"].string))"))
            } label: {
                HStack(spacing: 10) {
                    Circle().fill(tone).frame(width: 10, height: 10)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(vpn["headline"].string).font(.body.weight(.semibold))
                        Text("Torrent protection").font(.caption).foregroundStyle(.secondary)
                    }
                }
                .accessibilityElement(children: .combine)
            }
        } footer: {
            Text("Green: every torrent goes through the VPN, a kill switch stops them if it drops, and an open port lets others connect for speed. Orange: still protected, just slower. Red: not protected or stopped. Tap for details.")
        }
    }

    private func fact(_ name: String, _ value: String) -> some View {
        LabeledContent(name, value: value).font(.subheadline)
    }
}

/// Everything qBittorrent and Premiumize are fetching (refreshed every 2 s
/// while shown): progress, speed, time left; swipe to stop, start or
/// remove. Matinee's own only by default.
struct MatineeDownloads: View {
    @Environment(MatineeModel.self) private var model
    @State private var listing: J?
    @State private var mine: J?
    @AppStorage("matinee.downloads.filter") private var filter = "all"
    @AppStorage("matinee.downloads.mineOnly") private var mineOnly = true
    @State private var confirm: J?
    @State private var vpn: J?
    private var me: MatineeMe { .shared }

    var body: some View {
        List {
            if me.isOwner, let vpn { MatineeTorrentVPN(vpn: vpn) }
            Section {
                Picker("Show", selection: $filter) {
                    Text("All").tag("all")
                    Text("Active").tag("active")
                    Text("Done").tag("done")
                    Text("Problems").tag("problems")
                }
                .pickerStyle(.segmented)
                Toggle("Matinee's only", isOn: $mineOnly)
                Picker("Speed", selection: Binding(get: { speedMode }, set: { setSpeed($0) })) {
                    Text("Auto").tag("auto")
                    Text("Full").tag("full")
                    Text("Slow").tag("slow")
                }
            } footer: {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Matinee's only: just what Matinee grabbed and its media categories; off shows everything in qBittorrent. Speed: Auto follows the download windows in Server Settings, Slow leaves the connection free for watching.")
                    if let s = listing?["speed"], !s.isNull, !s["effective"].string.isEmpty {
                        Text("Now: " + s["effective"].string + (s["reason"].string.isEmpty ? "" : " (\(s["reason"].string))"))
                    }
                }
            }
            if let g = listing?["guard"], !g.string.isEmpty {
                Label(g.string, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.red).font(.subheadline)
            }
            Section {
                ForEach(items, id: \.id) { row($0) }
            }
        }
        .navigationTitle("Downloads")
        .overlay {
            if listing == nil { ProgressView() } else if items.isEmpty {
                ContentUnavailableView(filter == "all" ? "Nothing downloading" : "Nothing here", systemImage: "arrow.down.circle")
            }
        }
        .task {
            while !Task.isCancelled {
                if let r = await model.get("/api/downloads") { listing = r }
                try? await Task.sleep(for: .seconds(2))
            }
        }
        .task {
            guard me.isOwner else { return }
            while !Task.isCancelled {
                if let r = await model.get("/api/health/vpn") { vpn = r }
                try? await Task.sleep(for: .seconds(15))
            }
        }
        .task {
            while !Task.isCancelled {
                if let r = await model.get("/api/downloads/mine") { mine = r }
                try? await Task.sleep(for: .seconds(60))
            }
        }
        .confirmationDialog("Remove “\(confirm?["name"].string ?? "")”?", isPresented: Binding(get: { confirm != nil }, set: { if !$0 { confirm = nil } }),
                            titleVisibility: .visible, presenting: confirm) { it in
            Button("Remove, Keep Files") { remove(it, files: false) }
            Button("Remove with Files", role: .destructive) { remove(it, files: true) }
        } message: { _ in
            Text("Remove it from the list only, or its downloaded files too. Files already imported into the library stay either way.")
        }
    }

    private var speedMode: String { listing?["speed"]["mode"].string.lowercased() ?? "auto" }

    private func setSpeed(_ mode: String) {
        Task { if await model.call("POST", "/api/downloads/speed", ["mode": mode]) != nil, let r = await model.get("/api/downloads") { listing = r } }
    }

    private func ours(_ it: J) -> Bool {
        guard mineOnly, let mine, it["source"].string == "qbittorrent" else { return true }
        let h = it["id"].string.replacingOccurrences(of: "qbit:", with: "").lowercased()
        let cat = it["category"].string
        return mine["hashes"].array.contains { $0.string == h } || mine["categories"].array.contains { cat == $0.string || cat.hasPrefix($0.string + "/") }
    }

    private var items: [J] {
        (listing?["items"].array ?? []).filter(ours).filter { it in
            let c = it["class"].string
            switch filter {
            case "active": return ["dl", "stalled", "queued", "checking", "cloud"].contains(c)
            case "done": return ["done", "up"].contains(c)
            case "problems": return c == "error" || !it["error"].string.isEmpty
            default: return true
            }
        }
    }

    private func row(_ it: J) -> some View {
        let bad = it["class"].string == "error" || !it["error"].string.isEmpty
        let p = max(0, min(1, it["progress"].double))
        let qb = it["source"].string == "qbittorrent"
        return HStack(spacing: 12) {
            Text(qb ? "qB" : "PM").font(.caption.weight(.black))
                .foregroundStyle(qb ? Color.blue : Color.accentColor)
                .frame(width: 30, height: 30)
                .background((qb ? Color.blue : Color.accentColor).opacity(0.2), in: .rect(cornerRadius: 8))
                .accessibilityLabel(qb ? "qBittorrent" : "Premiumize")
            VStack(alignment: .leading, spacing: 5) {
                Text(it["name"].string).font(.subheadline.weight(.semibold)).lineLimit(2)
                ProgressView(value: p).tint(bad ? .red : p >= 1 ? .green : .blue)
                Text(detail(it)).font(.caption).foregroundStyle(bad ? Color.red : Color.secondary).lineLimit(2)
            }
        }
        .swipeActions(edge: .trailing) {
            Button("Remove", systemImage: "trash", role: .destructive) { confirm = it }
            if ["dl", "stalled", "queued", "up", "cloud"].contains(it["class"].string) {
                Button("Stop", systemImage: "pause.fill") { act(it, "pause") }.tint(.orange)
            }
            if it["class"].string == "stopped" || it["class"].string == "error" {
                Button(qb ? "Start" : "Try Again", systemImage: "play.fill") {
                    act(it, qb ? "resume" : (it["class"].string == "error" ? "retry" : "resume"))
                }
                .tint(.green)
            }
        }
    }

    private func detail(_ it: J) -> String {
        if !it["error"].string.isEmpty { return it["state"].string + ": " + it["error"].string }
        let size = it["size"].double > 0 ? "\(matineeSize(it["done"].double)) of \(matineeSize(it["size"].double))" : ""
        let rate = it["speed"].double > 0 ? matineeSize(it["speed"].double) + "/s" : ""
        return [it["state"].string, "\(Int(it["progress"].double * 100))%", size, rate, eta(it["eta"].double), it["category"].string]
            .filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private func eta(_ s: Double) -> String {
        guard s > 0, s < 8_640_000 else { return "" }
        let h = Int(s) / 3600, m = Int(s) / 60 % 60
        return h > 0 ? "\(h) h \(m) min left" : m > 0 ? "\(m) min left" : "under a minute left"
    }

    private func hash(_ it: J) -> String { it["id"].string.replacingOccurrences(of: "qbit:", with: "") }
    private func debridId(_ it: J) -> String { String(it["id"].string.drop { !$0.isNumber }) }

    private func act(_ it: J, _ action: String) {
        Task {
            if it["source"].string == "qbittorrent" {
                _ = await model.form("/api/qbit/" + (action == "pause" ? "torrents/stop" : "torrents/start"), [("hashes", hash(it))])
            } else {
                _ = await model.call("POST", "/api/downloads/debrid/\(debridId(it))/\(action)")
            }
            if let r = await model.get("/api/downloads") { listing = r }
        }
    }

    private func remove(_ it: J, files: Bool) {
        Task {
            if it["source"].string == "qbittorrent" {
                _ = await model.form("/api/qbit/torrents/delete", [("hashes", hash(it)), ("deleteFiles", files ? "true" : "false")])
            } else {
                _ = await model.call("POST", "/api/downloads/debrid/\(debridId(it))/delete" + (files ? "?files=true" : ""))
            }
            if let r = await model.get("/api/downloads") { listing = r }
        }
    }
}
