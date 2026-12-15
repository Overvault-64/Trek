import Foundation

/// What "Match your Mac" draws from: the one computer it follows, and whether that has said how
/// it looks since the app started (`LookStore.follow`).
nonisolated struct FollowedLook: Equatable, Sendable {
    /// A computer's host id and how it looks.
    struct Said: Equatable, Sendable {
        var host: String
        var look: MacLook
    }

    /// The followed computer; nil when none is paired.
    var host: String?
    /// Its snapshot has come. `look` is nil then from a Trek too old to send one.
    var heard = false
    var look: MacLook?
    /// The other computers that have said how they look.
    var others: [Said] = []
}

extension AppModel {
    /// The computers "Match your Mac" can follow, in pairing order, never this phone. Not the
    /// links' own order: one paired again goes to their end, and free Trek's can be put first.
    var lookComputers: [HostLink] {
        _ = pairingsVersion
        return Self.inPairingOrder(links.filter { !$0.isPhone }, PairedMac.all().map(\.hostId))
    }

    static func inPairingOrder(_ links: [HostLink], _ paired: [String]) -> [HostLink] {
        links.enumerated()
            .sorted { a, b in
                (paired.firstIndex(of: a.element.id) ?? .max, a.offset) < (paired.firstIndex(of: b.element.id) ?? .max, b.offset)
            }
            .map(\.element)
    }

    /// The computer "Match your Mac" follows: the one picked in Settings › Appearance, else the
    /// first paired. The same one whichever is connected, and whichever other screens show
    /// (`selected`), so the theme doesn't change with them.
    var lookComputer: HostLink? {
        let all = lookComputers
        return all.first { $0.id == lookHostId } ?? all.first
    }

    /// What `LookStore` follows.
    var followedLook: FollowedLook {
        guard let link = lookComputer else { return FollowedLook() }
        return FollowedLook(host: link.id, heard: link.lookHeard, look: link.look,
                            others: lookComputers.compactMap { l in
                                guard l !== link, let look = l.look else { return nil }
                                return .init(host: l.id, look: look)
                            })
    }

    /// A computer was forgotten: if its look was the one picked, the next one's is followed, and
    /// pairing it again later doesn't bring the choice back.
    func forgetLook(of hostId: String) {
        if lookHostId == hostId { lookHostId = nil }
    }
}
