import UIKit

/// A little more time from iOS when the app is left in the middle of something short.
enum BackgroundWork {
    /// Starts it; call what comes back when the work is done. `expired`: iOS is about to stop the
    /// app with it still undone.
    static func begin(_ name: String, expired: (@MainActor () -> Void)? = nil) -> @Sendable () -> Void {
        let held = Held()
        held.id = UIApplication.shared.beginBackgroundTask(withName: name) {
            expired?()
            held.end()
        }
        return { Task { @MainActor in held.end() } }
    }

    private final class Held {
        var id = UIBackgroundTaskIdentifier.invalid
        func end() {
            guard id != .invalid else { return }
            UIApplication.shared.endBackgroundTask(id)
            id = .invalid
        }
    }
}
