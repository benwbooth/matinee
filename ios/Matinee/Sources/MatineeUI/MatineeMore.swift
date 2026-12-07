import AcornKit
import MatineeClient
import SwiftUI

/// More (Home's account button): everything past the tabs, as the desktop
/// app's sidebar has it, plus the account (Incognito, Sign Out).
struct MatineeMore: View {
    @Environment(MatineeModel.self) private var model
    private var me: MatineeMe { .shared }

    var body: some View {
        List {
            Section {
                link("Sports", "sportscourt", "Leagues and events in the library", .sports)
                link("History", "clock.arrow.circlepath", "What you watched, newest first", .history)
                link("Requests", "tray.and.arrow.down", me.isOwner ? "What the family asked for: approve or deny" : "What you asked for and where it's at", .requests)
            }
            if me.isOwner {
                Section {
                    link("Downloads", "arrow.down.circle", "What the server is fetching right now", .downloads)
                    link("Server Settings", "gearshape.2", "How the server finds, downloads and keeps things", .serverSettings)
                } header: {
                    Text("Server")
                } footer: {
                    Text("Only the owner sees these.")
                }
            }
            Section {
                if me.isGrownUp {
                    Toggle(isOn: Binding(get: { me.incognito }, set: { on in Task { await me.setIncognito(on, model) } })) {
                        Label("Incognito", systemImage: "eye.slash")
                    }
                }
                Button { me.clear(); model.signOut() } label: {
                    Label("Sign Out", systemImage: "rectangle.portrait.and.arrow.right")
                }
                Button(role: .destructive) { me.clear(); model.signOut(forget: true) } label: {
                    Label("Sign Out and Forget Password", systemImage: "key.slash")
                }
            } header: {
                Text(me.name.isEmpty ? "Account" : me.name + (me.role.isEmpty ? "" : " · " + me.role.capitalized))
            } footer: {
                if me.isGrownUp {
                    Text("Incognito: while it's on, nothing you watch on this phone goes into your history or Continue Watching. Sign Out keeps your password behind Face ID.")
                } else {
                    Text("Sign Out keeps your password behind Face ID, so signing back in is one tap.")
                }
            }
        }
        .navigationTitle("More")
        .task { await me.load(model) }
    }

    private func link(_ title: String, _ icon: String, _ about: String, _ page: MatineePage) -> some View {
        NavigationLink(value: MatineeRoute.page(page)) {
            Label {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                    Text(about).font(.caption).foregroundStyle(.secondary)
                }
            } icon: {
                Image(systemName: icon)
            }
        }
    }
}

/// The Library tab: Movies, Shows or Sports, picked at the top.
struct MatineeLibraryTab: View {
    @Binding var kind: String

    var body: some View {
        MatineeLibrary(kind: kind, title: kind == "movie" ? "Movies" : kind == "series" ? "Shows" : "Sports")
            .id(kind)
            .safeAreaInset(edge: .top) {
                Picker("Library", selection: $kind) {
                    Text("Movies").tag("movie")
                    Text("Shows").tag("series")
                    Text("Sports").tag("sports")
                }
                .pickerStyle(.segmented)
                .padding(.horizontal)
                .padding(.bottom, 6)
                .background(.bar)
            }
    }
}
