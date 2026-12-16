import Foundation
import Testing
@testable import Trek

/// "Match your Mac" with two computers paired: a MacBook (Console, with a painting), paired first,
/// and T-Book (Trek's own look). It follows one of them, whichever answers first.
@MainActor @Suite(.serialized)
final class FollowedLookTests {
    private static let console = MacLook(.console, art: ArtPiece.named("builtin:paintings/notch").map { ArtChoice(piece: $0, placement: .chat, dim: 0) })
    private static let plain = MacLook(.trek, art: nil)

    private let defaults: UserDefaults
    private var store: LookStore
    private let model = AppModel(drafts: DraftStore(url: nil))
    private let macbook = machine("macbook", "MacBook Air")
    private let tbook = machine("tbook", "T-Book")
    private let phone = HostLink(paired: .phone, backend: PhoneHost())

    init() throws {
        defaults = try #require(UserDefaults(suiteName: "FollowedLookTests-\(UUID())"))
        store = LookStore(defaults: defaults)
        model.selectedHostId = nil
        model.lookHostId = nil
        model.links = [macbook, tbook, phone]
    }

    isolated deinit {
        model.selectedHostId = nil
        model.lookHostId = nil
    }

    private static func machine(_ id: String, _ name: String) -> HostLink {
        HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: name, hostId: id, transport: .plain), backend: RecordingBackend())
    }

    /// `link` connects and says how it looks; then the app draws, as `RootView` does.
    private func answers(_ link: HostLink, _ look: MacLook?) {
        link.connection = .connected
        link.look = look
        link.lookHeard = true
        draw()
    }
    private func draw() { store.follow(model.followedLook) }
    /// The app is started again: nothing has answered, and what it opens in is what was kept.
    private func relaunch() {
        for l in [macbook, tbook] {
            l.connection = .connecting
            l.look = nil
            l.lookHeard = false
        }
        store = LookStore(defaults: defaults)
    }
    /// What the next launch opens in, before any computer answers.
    private var opensIn: String { LookStore(defaults: defaults).look.id }

    @Test func theSecondComputerAnsweringFirstChangesNothing() {
        answers(macbook, Self.console)
        relaunch()
        #expect(store.look.id == "console", "the first frame")
        answers(tbook, Self.plain)
        #expect(store.look.id == "console", "T-Book is the first connected, not the one followed")
        #expect(store.art?.piece.spec == "builtin:paintings/notch")
        #expect(opensIn == "console")
        answers(macbook, Self.console)
        #expect(store.look.id == "console")
        #expect(opensIn == "console")
    }

    @Test func theFirstComputerAnsweringFirstIsFollowedToo() {
        answers(macbook, Self.console)
        answers(tbook, Self.plain)
        #expect(store.look.id == "console")
        // A change on the one followed comes through; one on the other doesn't.
        answers(tbook, MacLook(.alpenglow, art: nil))
        #expect(store.look.id == "console")
        answers(macbook, MacLook(.journal, art: nil))
        #expect(store.look.id == "journal" && store.art == nil)
        #expect(opensIn == "journal")
    }

    @Test func theFollowedOneNeverAnswering() {
        answers(macbook, Self.console)
        for _ in 0..<2 {
            relaunch()
            macbook.connection = .offline("")
            answers(tbook, Self.plain)
            #expect(store.look.id == "console")
            #expect(opensIn == "console")
        }
    }

    /// Nothing kept, and the followed one hasn't answered since it was paired: the other's look
    /// stands in, isn't kept, and goes when the followed one answers.
    @Test func withNothingKeptAnotherStandsIn() {
        answers(tbook, MacLook(.journal, art: nil))
        #expect(store.look.id == "journal")
        #expect(store.macHost == "tbook")
        #expect(opensIn == "trek", "not kept as the followed one's")
        // It stands in for good only until then, and another answering too doesn't take its place.
        let third = Self.machine("third", "Studio")
        model.links = [macbook, third, tbook, phone]
        answers(third, MacLook(.alpenglow, art: nil))
        #expect(store.look.id == "journal")
        answers(macbook, Self.console)
        #expect(store.look.id == "console" && store.macHost == "macbook")
        #expect(opensIn == "console")
    }

    /// A followed computer whose Trek is too old to say how it looks has answered all the same.
    @Test func anOldTrekThatAnsweredIsNotStoodInFor() {
        answers(macbook, nil)
        answers(tbook, MacLook(.journal, art: nil))
        #expect(store.look == .trek)
        relaunch()
        answers(tbook, MacLook(.journal, art: nil))
        #expect(store.look == .trek)
    }

    @Test func pickingAnotherComputerElsewhereChangesNothing() {
        answers(macbook, Self.console)
        answers(tbook, Self.plain)
        model.selectedHostId = "tbook"
        draw()
        #expect(model.selected === tbook, "Settings, Notes and Basecamp show T-Book")
        #expect(store.look.id == "console")
        #expect(opensIn == "console")
    }

    @Test func unpairingTheFollowedOneFollowsTheNext() {
        answers(macbook, Self.console)
        answers(tbook, MacLook(.journal, art: nil))
        model.links = [tbook, phone]
        draw()
        #expect(store.look.id == "journal")
        #expect(opensIn == "journal")
        // The last one gone: its look stays (this phone has none of its own to give).
        model.links = [phone]
        draw()
        #expect(store.look.id == "journal")
    }

    @Test func forgettingThePickedOneForgetsThePick() {
        model.lookHostId = "tbook"
        model.forgetLook(of: "macbook")
        #expect(model.lookComputer?.link === tbook)
        model.forgetLook(of: "tbook")
        #expect(model.lookHostId == nil)
        #expect(model.lookComputer?.link === macbook)
    }

    /// An install from before, with T-Book's look kept and nothing saying whose it was.
    @Test func anOldInstallsLookSettlesOnTheRightComputer() throws {
        defaults.set(try JSONEncoder.snake.encode(Self.plain), forKey: AppearanceKey.macLook)
        relaunch()
        answers(tbook, MacLook(.journal, art: nil))
        #expect(store.look == .trek, "what it had stays; T-Book's isn't put up")
        answers(macbook, Self.console)
        #expect(store.look.id == "console")
        relaunch()
        #expect(store.look.id == "console")
        answers(tbook, Self.plain)
        #expect(store.look.id == "console" && opensIn == "console")
    }

    @Test func theChooserPicksWhichIsFollowed() {
        #expect(model.lookComputers.map(\.id) == ["macbook", "tbook"], "computers only, never this phone")
        answers(macbook, Self.console)
        answers(tbook, MacLook(.journal, art: nil))
        model.lookHostId = "tbook"
        draw()
        #expect(store.look.id == "journal" && store.macHost == "tbook")
        #expect(AppModel(drafts: DraftStore(url: nil)).lookHostId == "tbook", "kept across launches")
        relaunch()
        answers(macbook, Self.console)
        #expect(store.look.id == "journal" && opensIn == "journal")
        // One that isn't connected: the look on screen stays until it answers.
        relaunch()
        model.lookHostId = "macbook"
        draw()
        #expect(store.look.id == "journal" && store.macHost == "tbook")
        answers(macbook, Self.console)
        #expect(store.look.id == "console")
        // Not paired any more: the first paired again.
        model.lookHostId = "gone"
        #expect(model.lookComputer?.link === macbook)
    }

    /// Paired again, a computer's link goes to the end; its place in the pairings is what counts.
    @Test func pairingAgainKeepsItsPlace() {
        let order = AppModel.lookComputers([tbook, phone, macbook], paired: [macbook.paired, tbook.paired])
        #expect(order.map(\.id) == ["macbook", "tbook"])
        #expect(AppModel.lookComputers([tbook, macbook], paired: []).map(\.id) == ["tbook", "macbook"])
    }

    /// Trek Plus ended: T-Book, picked, waits with no link but is still paired. It stays the one
    /// followed, its look kept, and the chooser still offers both.
    @Test func thePickedOneWaitingForPlusIsStillFollowed() {
        let before = PairedMac.all()
        defer {
            PairedMac.clear()
            before.forEach(PairedMac.save)
        }
        PairedMac.clear()
        PairedMac.save(macbook.paired)
        PairedMac.save(tbook.paired)
        model.mode = .live
        model.lookHostId = "tbook"
        answers(tbook, MacLook(.journal, art: nil))
        model.links = [macbook, phone]
        answers(macbook, Self.console)
        #expect(model.lookComputers.map(\.id) == ["macbook", "tbook"])
        #expect(model.lookComputer?.id == "tbook")
        #expect(store.look.id == "journal" && opensIn == "journal")
        // Forgotten, the next one is followed.
        model.forgetPaused("tbook")
        draw()
        #expect(store.look.id == "console" && opensIn == "console")
    }

    /// The demo's look is kept only where no computer's is, and goes when the demo does.
    @Test func theDemosLookNeverReplacesAComputers() {
        let demo = FollowedLook(host: PairedMac.demo.hostId, heard: true, look: MacLook(.alpenglow, art: nil))
        store.follow(demo)
        #expect(opensIn == "alpenglow")
        draw()
        #expect(store.look == .trek && opensIn == "trek")
        answers(macbook, Self.console)
        store.follow(demo)
        #expect(store.look.id == "alpenglow" && opensIn == "console")
        relaunch()
        draw()
        #expect(store.look.id == "console")
    }
}
