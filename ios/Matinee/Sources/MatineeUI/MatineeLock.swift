import AcornKit
import LocalAuthentication
import SwiftUI
import UIKit

/// Matinee locks whenever you leave it: Acorn going to the background, or
/// going to another of Acorn's apps (and when Acorn starts). Coming back
/// asks for Face ID (or the phone's passcode) before anything shows. Kids'
/// and guests' accounts (kids mode) never lock.
///
/// The cover is a presented controller over everything of Matinee's, so it
/// covers the player too (which is itself presented over the app).
@MainActor
enum MatineeLock {
    private static weak var host: UIViewController?
    /// Locked since leaving; the cover shows whenever Matinee is in front.
    private(set) static var locked = true
    private static var asking = false

    /// The last signed-in role, kept for starting up before /api/me answers.
    static let roleKey = "matinee.lastRole"

    /// Kids mode: a kid's or guest's account is signed in.
    static var kidsMode: Bool {
        let role = MatineeMe.shared.me == nil ? (UserDefaults.standard.string(forKey: roleKey) ?? "") : MatineeMe.shared.role
        return role == "kid" || role == "guest"
    }

    /// Matinee was left: lock it (and cover it now when it's still on screen,
    /// so the app switcher's picture doesn't show it).
    static func leave(model: MatineeModel, onScreen: Bool) {
        guard model.signedIn, !kidsMode else { return }
        locked = true
        if onScreen { cover(model: model, animated: false) }
    }

    /// Matinee is in front again: the cover, and Face ID straight away.
    static func arrive(model: MatineeModel) {
        guard locked else { return }
        #if DEBUG
        // Simulator tests (`-matineeTestToken`) have no one to unlock it.
        if UserDefaults.standard.string(forKey: "matineeTestToken") != nil { locked = false; return }
        #endif
        guard model.signedIn, !kidsMode else {
            locked = false
            return
        }
        cover(model: model, animated: false)
        Task { await unlock(model: model) }
    }

    private static func cover(model: MatineeModel, animated: Bool) {
        guard host == nil, let top = topController() else { return }
        let c = UIHostingController(rootView: MatineeLockView(model: model))
        c.modalPresentationStyle = .overFullScreen
        c.modalTransitionStyle = .crossDissolve
        c.view.backgroundColor = .black
        host = c
        top.present(c, animated: animated)
    }

    /// Face ID, else the passcode; unlocks on success.
    static func unlock(model: MatineeModel) async {
        guard locked, !asking else { return }
        // A kid signed in on this phone after it locked: nothing to guard.
        if !model.signedIn || kidsMode { open(); return }
        asking = true
        defer { asking = false }
        let ctx = LAContext()
        var error: NSError?
        guard ctx.canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) else {
            // No passcode on the phone: nothing to check against.
            open()
            return
        }
        let ok = (try? await ctx.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: "Unlock Matinee")) ?? false
        if ok { open() }
    }

    private static func open() {
        locked = false
        host?.dismiss(animated: true)
        host = nil
    }

    /// Just signed in: no need to ask again.
    static func signedIn() {
        locked = false
    }

    /// Signing out from the lock screen (to let someone else sign in).
    static func signOut(model: MatineeModel) {
        MatineePlayerPresenter.close(model: model)
        model.signOut()
        MatineeMe.shared.clear()
        open()
    }

    private static func topController() -> UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let scene = scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
        var c = scene?.windows.first { $0.isKeyWindow }?.rootViewController ?? scene?.windows.first?.rootViewController
        while let p = c?.presentedViewController { c = p }
        return c
    }
}

/// The lock screen: Unlock with Face ID, or sign out.
struct MatineeLockView: View {
    let model: MatineeModel
    @State private var busy = false

    var body: some View {
        VStack(spacing: 18) {
            Spacer()
            Image(systemName: "lock.fill").font(.system(size: 44)).foregroundStyle(Color(red: 0.98, green: 0.72, blue: 0.28))
            Text("Matinee is locked").font(.title2.bold())
            Text("Unlock to keep watching.").foregroundStyle(.secondary)
            Spacer()
            Button {
                Task {
                    busy = true
                    await MatineeLock.unlock(model: model)
                    busy = false
                }
            } label: {
                Label("Unlock with \(SavedLogin.biometryName)", systemImage: SavedLogin.biometrySymbol).bold()
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent).controlSize(.large)
            .tint(Color(red: 0.98, green: 0.72, blue: 0.28))
            .disabled(busy)
            .help("Asks for \(SavedLogin.biometryName), or the phone's passcode")
            Button("Sign Out") { MatineeLock.signOut(model: model) }
                .foregroundStyle(.secondary)
                .help("Signs out of Matinee here, so someone else can sign in")
        }
        .padding(32)
        .frame(maxWidth: 420)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color.black)
        .preferredColorScheme(.dark)
    }
}
