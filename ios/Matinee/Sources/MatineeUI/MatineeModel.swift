import AcornKit
import MatineeClient
import AVFoundation
import Foundation
import Observation
import UIKit

/// Matinee's state: the server, this device's session, and calls through
/// matinee-client (Rust). Replies stay JSON (`J`), as the server sends them.
@MainActor
@Observable
public final class MatineeModel {
    public static let defaultServer = "https://matinee.benwbooth-nixos.duckdns.org"

    private(set) var serverURL: String
    private(set) var client: MatineeClient
    private(set) var signedIn: Bool
    /// A user name and password are saved behind Face ID.
    private(set) var savedLogin = SavedLogin.isSaved(.matinee)
    /// The sign-in screen asks for Face ID by itself (not right after Sign Out).
    var autoUnlock = true
    var busy = false
    /// A short note at the bottom of the screen (an error, mostly).
    var message: String?
    /// What's playing full screen (nil: nothing).
    var playing: MatineePlay?
    /// Bumped when watching changes progress (home and title pages reload).
    private(set) var revision = 0

    init() {
        var server = UserDefaults.standard.string(forKey: "matinee.server") ?? Self.defaultServer
        var token = Keychain.get("matinee.session") ?? ""
        #if DEBUG
        // Simulator tests (scripts/sim): `-matineeTestServer URL -matineeTestToken T`
        // point at a scratch server without signing in. Debug builds only.
        if let s = UserDefaults.standard.string(forKey: "matineeTestServer"), let t = UserDefaults.standard.string(forKey: "matineeTestToken") {
            server = s
            token = t
        }
        #endif
        serverURL = server
        client = MatineeClient(server: server, token: token)
        signedIn = !token.isEmpty
        installCookie(token)
    }

    // MARK: session

    func signIn(username: String, password: String, server: String) async -> String? {
        busy = true
        defer { busy = false }
        let server = server.trimmingCharacters(in: .whitespacesAndNewlines)
        if !server.isEmpty, server != serverURL {
            serverURL = server
            UserDefaults.standard.set(server, forKey: "matinee.server")
            client = MatineeClient(server: server, token: "")
        }
        do {
            let token = try await client.login(username: username, password: password, device: "Acorn on iPhone")
            Keychain.set("matinee.session", token)
            installCookie(token)
            signedIn = true
            savedLogin = await SavedLogin.save(.matinee, username: username, password: password)
            return nil
        } catch {
            return error.localizedDescription
        }
    }

    /// Signs in with the user name and password saved behind Face ID.
    func unlock() async -> String? {
        guard let login = await SavedLogin.load(.matinee, reason: "Sign in to Matinee") else {
            savedLogin = SavedLogin.isSaved(.matinee)
            return nil
        }
        return await signIn(username: login.username, password: login.password, server: serverURL)
    }

    /// Ends the session; the saved sign-in stays (Face ID signs back in)
    /// unless `forget`.
    func signOut(forget: Bool = false) {
        client.signOut()
        Keychain.set("matinee.session", nil)
        installCookie("")
        autoUnlock = false
        signedIn = false
        if forget {
            SavedLogin.forget(.matinee)
            savedLogin = false
        }
    }

    /// The session as a cookie for the server's host, so image loads
    /// (AsyncImage) send it; the player gets it through its asset options.
    private func installCookie(_ token: String) {
        guard let host = URL(string: client.server())?.host() else { return }
        let storage = HTTPCookieStorage.shared
        for c in storage.cookies ?? [] where c.name == "matinee_session" && c.domain.hasSuffix(host) {
            storage.deleteCookie(c)
        }
        if let c = cookie(token) { storage.setCookie(c) }
    }

    func cookie(_ token: String? = nil) -> HTTPCookie? {
        let token = token ?? client.token()
        guard !token.isEmpty, let url = URL(string: client.server()), let host = url.host() else { return nil }
        return HTTPCookie(properties: [
            .name: "matinee_session", .value: token, .domain: host, .path: "/",
            .secure: url.scheme == "https" ? "TRUE" : "FALSE",
        ])
    }

    // MARK: calls

    func get(_ path: String) async -> J? { await call("GET", path) }

    func call(_ method: String, _ path: String, _ body: [String: Any]? = nil) async -> J? {
        do {
            let text = try await client.call(method: method, path: path, body: body.map { J.object($0) })
            return J(json: text.isEmpty ? "null" : text)
        } catch MatineeError.SignIn {
            signedIn = false
            return nil
        } catch {
            message = error.localizedDescription
            return nil
        }
    }

    /// Pictures, loaded with the session (the image cache answers only
    /// signed-in requests) and kept in memory.
    private let images = NSCache<NSURL, UIImage>()

    func loadImage(_ url: URL) async -> UIImage? {
        if let hit = images.object(forKey: url as NSURL) { return hit }
        var req = URLRequest(url: url)
        let token = client.token()
        if !token.isEmpty { req.setValue("matinee_session=\(token)", forHTTPHeaderField: "Cookie") }
        guard let (data, resp) = try? await URLSession.shared.data(for: req),
              (resp as? HTTPURLResponse)?.statusCode == 200, let img = UIImage(data: data) else { return nil }
        images.setObject(img, forKey: url as NSURL)
        return img
    }

    /// An image through the server's resizing cache.
    func image(_ src: String, width: Int) -> URL? {
        src.isEmpty ? nil : URL(string: client.imageUrl(src: src, width: UInt32(width)))
    }

    // MARK: playing

    /// Opens the player for a title (its next or resumed episode), an
    /// episode or a file; `start` nil resumes.
    func play(title: Int64? = nil, episode: Int64? = nil, file: Int64? = nil, start: Double? = nil, name: String = "") {
        playing = MatineePlay(target: PlayTarget(titleId: title, episodeId: episode, fileId: file, start: start, audio: nil,
                                                 maxHeight: UInt32(Self.videoHeight)),
                              name: name)
    }

    func watched() { revision += 1 }

    /// The video height worth sending: sideways, a film's height is the
    /// screen's short side (1206 px here), so 1080p is all it shows. 4K would
    /// be four times the data for nothing, and stalls on Wi-Fi.
    private static var videoHeight: Int { 1080 }
}

/// One thing to play, for the full-screen player.
struct MatineePlay: Identifiable {
    let id = UUID()
    let target: PlayTarget
    let name: String
}

extension J {
    /// A title card's fields (TitleCard in matinee-core).
    var titleId: Int64 { Int64(self["id"].int) }
    var poster: String { self["poster"].string }
    var fanart: String { self["fanart"].string }
    var year: String { self["year"].isNull ? "" : self["year"].string }
}

/// Matinee's errors in words (UniFFI's own description is the type name).
extension MatineeError: LocalizedError {
    public var errorDescription: String? {
        switch self {
        case .SignIn: return "Sign in to Matinee again."
        case .Offline(let message): return "Can't reach Matinee. Away from home, connect the VPN. (\(message))"
        case .Failed(let message): return message
        }
    }
}
