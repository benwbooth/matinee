import AcornKit
import MatineeClient
import Foundation
import Observation
import SwiftUI

/// Who's signed in (`GET /api/me`): the role decides what the More tab
/// offers, and Incognito is per device.
@MainActor
@Observable
final class MatineeMe {
    static let shared = MatineeMe()
    private(set) var me: J?

    var role: String { me?["role"].string.lowercased() ?? "" }
    var isOwner: Bool { role == "owner" }
    /// Owners and adults: Incognito, clearing history.
    var isGrownUp: Bool { role == "owner" || role == "adult" }
    var isKid: Bool { role == "kid" || role == "guest" }
    var incognito: Bool { me?["private"].bool ?? false }
    var name: String {
        let d = me?["display_name"].string ?? ""
        return d.isEmpty ? (me?["username"].string ?? "") : d
    }

    func load(_ model: MatineeModel) async {
        if let m = await model.get("/api/me"), !m.isNull {
            me = m
            UserDefaults.standard.set(role, forKey: MatineeLock.roleKey)
        }
    }

    func setIncognito(_ on: Bool, _ model: MatineeModel) async {
        if let m = await model.call("POST", "/api/me/private", ["on": on]), !m.isNull { me = m } else { await load(model) }
        model.message = on ? "Incognito is on: nothing you watch here is saved." : "Incognito is off: watching is saved again."
    }

    func clear() {
        me = nil
        UserDefaults.standard.removeObject(forKey: MatineeLock.roleKey)
    }
}

extension MatineeModel {
    /// A form POST (qBittorrent's API through `/api/qbit/...`).
    func form(_ path: String, _ fields: [(String, String)]) async -> Bool {
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))
        let body = fields.map { "\($0.0)=\($0.1.addingPercentEncoding(withAllowedCharacters: allowed) ?? $0.1)" }.joined(separator: "&")
        do {
            _ = try await client.form(path: path, form: body)
            return true
        } catch {
            message = error.localizedDescription
            return false
        }
    }
}

/// Text for a query string value.
func matineeQuery(_ s: String) -> String {
    s.addingPercentEncoding(withAllowedCharacters: .alphanumerics.union(CharacterSet(charactersIn: "-._~"))) ?? s
}

/// A small 2:3 poster for list rows.
struct MatineeThumb: View {
    let src: String
    var width: CGFloat = 44

    var body: some View {
        MatineeImage(src: src, width: 185)
            .frame(width: width, height: width * 1.5)
            .clipShape(.rect(cornerRadius: 6, style: .continuous))
            .overlay {
                if src.isEmpty { Image(systemName: "film").foregroundStyle(.tertiary) }
            }
    }
}

/// Bytes in words ("1.4 GB").
func matineeSize(_ b: Double) -> String {
    ByteCountFormatter.string(fromByteCount: Int64(b), countStyle: .file)
}

/// Home's account button: opens More (the account — Incognito, Sign Out —
/// and every place past the tabs: Sports, History, Requests, Downloads,
/// Server Settings). The tab bar holds five with Search, and Calendar took
/// More's place.
struct MatineeAccountMenu: View {
    private var me: MatineeMe { .shared }

    var body: some View {
        NavigationLink(value: MatineeRoute.page(.more)) {
            Image(systemName: me.incognito ? "eye.slash.circle.fill" : "person.crop.circle")
                .foregroundStyle(me.incognito ? Color.red : Color.accentColor)
        }
        .accessibilityLabel("Account and more")
    }
}
