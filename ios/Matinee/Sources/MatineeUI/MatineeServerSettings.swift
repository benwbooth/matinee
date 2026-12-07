import AcornKit
import MatineeClient
import SwiftUI

/// The server's settings (owner): groups in plain words, a search, every
/// setting with what it does, "Changed" and Reset, advanced plumbing behind
/// a switch. Edits are kept until Save (PATCH /api/settings).
struct MatineeServerSettings: View {
    @Environment(MatineeModel.self) private var model
    @State private var store = SettingsStore()
    @State private var query = ""

    var body: some View {
        List {
            if query.trimmingCharacters(in: .whitespaces).isEmpty {
                SettingsGroupList(store: store)
            } else {
                SettingsSearchResults(store: store, query: query)
            }
        }
        .navigationTitle("Server Settings")
        .searchable(text: $query, prompt: "Find a setting")
        .overlay { if store.list == nil { ProgressView() } }
        .safeAreaInset(edge: .bottom) { SaveBar(store: store) }
        .task { if store.list == nil { await store.load(model) } }
    }
}

/// The groups, each with how many settings differ from the default.
private struct SettingsGroupList: View {
    @Bindable var store: SettingsStore

    var body: some View {
        Section {
            ForEach(SettingsStore.groups, id: \.id) { g in
                NavigationLink {
                    SettingsGroupView(store: store, title: g.title, about: g.about) { store.groupOf($0["section"].string) == g.id }
                } label: {
                    row(g.title, g.about, store.changedCount(g.id))
                }
            }
        } footer: {
            Text("A number beside a group counts the settings changed from their defaults.")
        }
        Section {
            Toggle("Show Advanced", isOn: $store.advanced)
        } footer: {
            Text("Addresses, folders, logins, tuning and settings for apps that are switched off.")
        }
    }

    private func row(_ title: String, _ about: String, _ n: Int) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                Text(about).font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
            if n > 0 {
                Text("\(n)").font(.caption.bold()).padding(.horizontal, 7).padding(.vertical, 2)
                    .background(Color(white: 0.2), in: .capsule)
                    .accessibilityLabel("\(n) changed from the default")
            }
        }
    }
}

private struct SettingsSearchResults: View {
    @Bindable var store: SettingsStore
    let query: String

    private var found: [J] {
        let q = query.lowercased()
        return store.visible.filter { s in
            let text: String = [s["label"].string, s["help"].string, s["section"].string, s["key"].string].joined(separator: " ")
            return text.lowercased().contains(q)
        }
    }

    var body: some View {
        let list = found
        if list.isEmpty {
            Text(store.advanced ? "No setting matches." : "No setting matches. Advanced settings aren't searched while they're hidden.").foregroundStyle(.secondary)
        }
        ForEach(list, id: \.id) { s in SettingRow(store: store, setting: s) }
    }
}

@MainActor
@Observable
final class SettingsStore {
    var list: [J]?
    /// key → new value (NSNull restores the default).
    var edits: [String: Any] = [:]
    var advanced = false
    var keyGuide: String?

    static let groups: [(id: String, title: String, about: String, sections: [String])] = [
        ("general", "General", "The server's name and address, and notifications on your phone", ["General", "Notifications"]),
        ("getting", "Getting New Things", "How Matinee looks for and grabs what you add: how often, which sites, where details come from", ["Acquisition", "Indexers", "Metadata"]),
        ("downloads", "Downloads", "Premiumize, qBittorrent, when downloads run and how fast", ["Downloads", "Premiumize", "qBittorrent"]),
        ("streams", "Streaming", "How big and how sharp the streams you're offered are, on a phone and on a computer", ["Streams"]),
        ("naming", "File Names", "Where things go on the drive and how files and folders are named", ["Naming"]),
        ("subtitles", "Subtitles", "Which languages, finding them, and syncing them to the speech", ["Subtitles"]),
        ("cleanup", "Clean-up", "When watched files are deleted, and what happens when the drive fills up", ["Clean-up"]),
        ("requests", "Requests & Discover", "What family members can ask for, and what Discover shows", ["Requests", "Discover"]),
        ("library", "Library", "Where the library is and what Matinee reads into it", ["Library", "Library import"]),
        ("maintenance", "Maintenance", "Backups, history, logs, health checks and the VPN", ["Backups", "History", "Logs", "Health", "VPN"]),
    ]

    func groupOf(_ section: String) -> String { Self.groups.first { $0.sections.contains(section) }?.id ?? "general" }

    func retired(_ k: String) -> Bool {
        k.range(of: #"^library\.(sonarr|radarr|sportarr)_"#, options: .regularExpression) != nil
            || ["library.jellyfin_url", "library.jellyfin_username", "library.jellyfin_password", "requests.seerr_dir"].contains(k)
            || k.range(of: #"^requests\.(radarr|sonarr)_"#, options: .regularExpression) != nil
            || k.range(of: #"^acquire\..*_mode$"#, options: .regularExpression) != nil
    }

    func isAdvanced(_ k: String) -> Bool {
        retired(k) || k.range(of: #"^(vpn|metadata|indexers)\."#, options: .regularExpression) != nil || [
            "health.docker_url", "health.containers", "health.media_path", "qbit.url", "qbit.username", "qbit.password",
            "notify.ntfy_reply_url", "cleanup.legacy_dir", "cleanup.categories_movies", "cleanup.categories_shows", "cleanup.categories_sports", "downloads.debrid_dir",
            "downloads.debrid_retries", "downloads.debrid_lifetime_hours", "downloads.debrid_cleanup_minutes", "downloads.debrid_parallel", "subtitles.whisper_model",
            "subtitles.addons", "subtitles.searches_per_pass", "logs.level", "library.path_map", "library.stremio_storage", "library.jellyfin_db",
            "library.jellyfin_metadata", "acquire.searches_per_hour",
        ].contains(k)
    }

    var visible: [J] { (list ?? []).filter { advanced || !isAdvanced($0["key"].string) } }

    func changedCount(_ group: String) -> Int {
        (list ?? []).filter { groupOf($0["section"].string) == group && $0["value"].text != $0["default"].text }.count
    }

    func value(_ s: J) -> J {
        if let e = edits[s["key"].string] { return e is NSNull ? s["default"] : J(e) }
        return s["value"]
    }

    func set(_ s: J, _ v: Any) {
        let key = s["key"].string
        if J(v).text == s["value"].text { edits[key] = nil } else { edits[key] = v }
    }

    func load(_ model: MatineeModel) async {
        if let r = await model.get("/api/settings") { list = r.array; edits = [:] } else if list == nil { list = [] }
    }

    func save(_ model: MatineeModel) async {
        if let r = await model.call("PATCH", "/api/settings", edits) { list = r.array; edits = [:]; model.message = "Saved." }
    }
}

/// One group's settings, by section.
struct SettingsGroupView: View {
    @Bindable var store: SettingsStore
    let title: String
    let about: String
    let include: (J) -> Bool

    var body: some View {
        let shown = store.visible.filter { include($0) }
        let sections = shown.reduce(into: [String]()) { if !$0.contains($1["section"].string) { $0.append($1["section"].string) } }
        List {
            Section { } footer: { Text(about) }
            ForEach(sections, id: \.self) { sec in
                Section(sec) {
                    ForEach(shown.filter { $0["section"].string == sec }, id: \.id) { s in SettingRow(store: store, setting: s) }
                }
            }
            if shown.isEmpty { Text("Nothing here.").foregroundStyle(.secondary) }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .safeAreaInset(edge: .bottom) { SaveBar(store: store) }
    }
}

/// "3 unsaved changes  Discard  Save".
struct SaveBar: View {
    @Environment(MatineeModel.self) private var model
    @Bindable var store: SettingsStore

    var body: some View {
        if !store.edits.isEmpty {
            HStack {
                Text(store.edits.count == 1 ? "1 unsaved change" : "\(store.edits.count) unsaved changes").font(.subheadline).foregroundStyle(.secondary)
                Spacer()
                Button("Discard") { store.edits = [:] }
                Button("Save") { Task { await store.save(model) } }.buttonStyle(.borderedProminent).foregroundStyle(.black)
            }
            .padding(.horizontal)
            .padding(.vertical, 10)
            .background(.bar)
        }
    }
}

/// A setting: its name, what it does, and a control for its kind
/// (text, secret, number, toggle, choice, list).
struct SettingRow: View {
    @Bindable var store: SettingsStore
    let setting: J

    private var key: String { setting["key"].string }
    private var kind: String { setting["kind"]["type"].string }
    private var val: J { store.value(setting) }
    private var changed: Bool { setting["value"].text != setting["default"].text }
    private var edited: Bool { store.edits[key] != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text(setting["label"].string).font(.subheadline.weight(.semibold))
                if changed { tag("Changed", Color.accentColor) }
                if store.retired(key) { tag("Retired app", .secondary) }
                if edited { tag("Unsaved", .blue) }
                Spacer(minLength: 0)
                if kind == "toggle" {
                    Toggle(setting["label"].string, isOn: Binding(get: { val.bool }, set: { store.set(setting, $0) })).labelsHidden()
                }
            }
            if !setting["help"].string.isEmpty {
                Text(setting["help"].string).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            control
            HStack {
                if key == "tmdb.api_key" || key == "omdb.api_key" {
                    Button(setting["value"].string == "set" ? "Change Key…" : "Get a Free Key…") { store.keyGuide = String(key.split(separator: ".")[0]) }
                        .buttonStyle(.bordered).controlSize(.small)
                }
                Spacer()
                if changed || edited {
                    Button("Reset") { store.set(setting, NSNull()) }.font(.caption).controlSize(.small)
                        .accessibilityHint("Back to the default: " + defaultText)
                }
            }
        }
        .padding(.vertical, 4)
        .sheet(isPresented: Binding(get: { store.keyGuide != nil && store.keyGuide == key.split(separator: ".").first.map(String.init) },
                                    set: { if !$0 { store.keyGuide = nil } })) {
            KeyGuideView(service: store.keyGuide ?? "tmdb", store: store)
        }
    }

    private var defaultText: String {
        let d = setting["default"]
        if let s = d.raw as? String { return s.isEmpty ? "empty" : s }
        return d.text
    }

    private func tag(_ t: String, _ c: Color) -> some View {
        Text(t).font(.caption2).foregroundStyle(c).padding(.horizontal, 6).padding(.vertical, 1).background(c.opacity(0.18), in: .capsule)
    }

    @ViewBuilder private var control: some View {
        switch kind {
        case "text":
            TextField(defaultText, text: Binding(get: { val.string }, set: { store.set(setting, $0) }))
                .textFieldStyle(.roundedBorder).textInputAutocapitalization(.never).autocorrectionDisabled()
        case "secret":
            SecureField(setting["value"].string == "set" ? "Saved; type to replace" : "Not set",
                        text: Binding(get: { edited ? val.string : "" }, set: { store.set(setting, $0) }))
                .textFieldStyle(.roundedBorder)
        case "number":
            HStack {
                TextField("", text: Binding(get: { val.isNull ? "" : val.string }, set: { if let n = Int($0) { store.set(setting, n) } }))
                    .keyboardType(.numberPad).textFieldStyle(.roundedBorder).frame(maxWidth: 140)
                let o = setting["kind"]
                Text([o["unit"].string, o["min"].isNull ? "" : "from \(o["min"].int) to \(o["max"].int)"].filter { !$0.isEmpty }.joined(separator: ", "))
                    .font(.caption).foregroundStyle(.tertiary)
            }
        case "choice":
            let options = setting["kind"]["options"].array
            Picker(setting["label"].string, selection: Binding(get: { val.text }, set: { t in
                if let o = options.first(where: { $0[0].text == t }) { store.set(setting, o[0].raw) }
            })) {
                ForEach(options.indices, id: \.self) { i in Text(options[i][1].string).tag(options[i][0].text) }
            }
            .pickerStyle(.menu)
        case "list":
            TextEditor(text: Binding(get: { val.array.map(\.string).joined(separator: "\n") },
                                     set: { store.set(setting, $0.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }) }))
                .font(.caption.monospaced()).frame(minHeight: 80).scrollContentBackground(.hidden)
                .background(Color(white: 0.12), in: .rect(cornerRadius: 8))
            Text("One per line.").font(.caption2).foregroundStyle(.tertiary)
        default:
            EmptyView()
        }
    }
}

/// Step by step to a free TMDB or OMDb key: open the site, paste the key,
/// and the server checks it before saving it (POST /api/keys/check).
struct KeyGuideView: View {
    @Environment(MatineeModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    let service: String
    let store: SettingsStore
    @State private var key = ""
    @State private var busy = false
    @State private var error: String?

    private var name: String { service == "tmdb" ? "TMDB" : "OMDb" }
    private var gives: String {
        service == "tmdb" ? "The full cast with photos, who made it, where it streams (Netflix, Prime Video…) and a richer Discover page."
            : "Rotten Tomatoes and Metacritic scores beside IMDb's on title pages."
    }
    private var url: URL { URL(string: service == "tmdb" ? "https://www.themoviedb.org/settings/api" : "https://www.omdbapi.com/apikey.aspx")! }
    private var steps: [String] {
        let address = model.serverURL.replacingOccurrences(of: #"/+$"#, with: "", options: .regularExpression)
        return service == "tmdb" ? [
            "Sign up at themoviedb.org (free) and confirm the email it sends you.",
            "Open your API settings (the button below) and tap “Create” or “Request an API key”. Pick “Developer”.",
            "Accept the terms and fill in the short form: type of use “Personal”, application name “Matinee”, URL “\(address)”, and a sentence such as “Personal media server”.",
            "Copy the “API Key” (32 letters and numbers), not the much longer “API Read Access Token”.",
            "Paste it below and tap Check and Save.",
        ] : [
            "Open OMDb's key page (the button below), choose “FREE! (1,000 daily limit)”, and fill in your email, name and “Personal media server” as the use.",
            "OMDb emails you the key with an activation link. Tap the link first: the key doesn't work until you do.",
            "Copy the key (8 letters and numbers) from the email.",
            "Paste it below and tap Check and Save.",
        ]
    }

    var body: some View {
        NavigationStack {
            Form {
                Section { Text(gives).foregroundStyle(.secondary) }
                Section("Steps") {
                    ForEach(steps.indices, id: \.self) { i in
                        HStack(alignment: .top, spacing: 10) {
                            Text("\(i + 1)").font(.caption.bold()).foregroundStyle(.black)
                                .frame(width: 22, height: 22).background(Color.accentColor, in: .circle)
                            Text(steps[i]).font(.subheadline)
                        }
                    }
                    Button { openURL(url) } label: { Label("Open \(name)'s \(service == "tmdb" ? "API" : "Key") Page", systemImage: "arrow.up.right.square") }
                }
                Section {
                    TextField("Paste your \(name) key here", text: $key)
                        .textInputAutocapitalization(.never).autocorrectionDisabled().onSubmit(check)
                } footer: {
                    if let error { Text(error).foregroundStyle(.red) }
                }
            }
            .navigationTitle("Get a Free \(name) Key")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(busy ? "Checking…" : "Check and Save", action: check)
                        .disabled(busy || key.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
        }
    }

    private func check() {
        let k = key.trimmingCharacters(in: .whitespaces)
        guard !k.isEmpty, !busy else { return }
        busy = true
        error = nil
        Task {
            defer { busy = false }
            do {
                let msgText = try await model.client.call(method: "POST", path: "/api/keys/check", body: J.object(["service": service, "key": k]))
                let msg = J(json: msgText).string
                let listText = try await model.client.call(method: "PATCH", path: "/api/settings", body: J.object(["\(service).api_key": k]))
                store.list = J(json: listText).array
                store.edits["\(service).api_key"] = nil
                model.message = (msg.isEmpty ? "The key works." : msg) + " Saved."
                dismiss()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}
