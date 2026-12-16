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

/// A paired computer "Match your Mac" can follow. One waiting for Trek Plus has no link, and is
/// paired all the same.
struct LookComputer: Identifiable {
    var paired: PairedMac
    var link: HostLink?

    var id: String { paired.hostId }
    var name: String { link?.name ?? paired.hostName }
    var kind: MachineKind { MachineKind(platform: paired.platform) }
}

extension AppModel {
    /// The computers "Match your Mac" can follow, in pairing order, never this phone.
    var lookComputers: [LookComputer] {
        _ = pairingsVersion
        return Self.lookComputers(links, paired: mode == .live ? PairedMac.all() : [])
    }

    /// The pairings' order, not the links': a computer paired again goes to the links' end.
    static func lookComputers(_ links: [HostLink], paired: [PairedMac]) -> [LookComputer] {
        let links = links.filter { !$0.isPhone }
        let known = Set(paired.map(\.hostId))
        return paired.map { p in
            let link = links.first { $0.id == p.hostId }
            return LookComputer(paired: link?.paired ?? p, link: link)
        } + links.filter { !known.contains($0.id) }.map { LookComputer(paired: $0.paired, link: $0) }
    }

    /// The computer "Match your Mac" follows: the one picked in Settings › Appearance, else the
    /// first paired. The same one whichever is connected, and whichever other screens show
    /// (`selected`), so the theme doesn't change with them.
    var lookComputer: LookComputer? {
        let all = lookComputers
        return all.first { $0.id == lookHostId } ?? all.first
    }

    /// What `LookStore` follows.
    var followedLook: FollowedLook {
        guard let one = lookComputer else { return FollowedLook() }
        return FollowedLook(host: one.id, heard: one.link?.lookHeard ?? false, look: one.link?.look,
                            others: lookComputers.compactMap { l in
                                guard l.id != one.id, let look = l.link?.look else { return nil }
                                return .init(host: l.id, look: look)
                            })
    }

    /// A computer was forgotten: if its look was the one picked, the next one's is followed, and
    /// pairing it again later doesn't bring the choice back.
    func forgetLook(of hostId: String) {
        if lookHostId == hostId { lookHostId = nil }
    }
}
