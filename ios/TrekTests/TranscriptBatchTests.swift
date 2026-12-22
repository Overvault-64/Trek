import Testing
import UIKit
@testable import Trek

/// Rows going in and out of the transcript list never leave UIKit with counts that don't add up.
/// On 21 November 2026 (0.4.63, a Simulator) the app stopped in `performBatchUpdates`
/// (`_Bug_Detected_In_Client_Of_UICollectionView_Invalid_Batch_Updates`). The crash report doesn't
/// say which counts were off, and these cases (a stale layout, let-go data, no window) don't bring
/// it back on the code before the fix either: they hold the list to UIKit's contract (the rows
/// change inside the batch) so a change that breaks it shows here, not on a phone.
@MainActor
struct TranscriptBatchTests {
    private let store = ThreadStore(id: "h:t1", host: "h", summary: nil)
    private let model = AppModel()

    /// What the rows draw with, as the thread view hands it over.
    private func environment(calm: Bool = true) -> TranscriptEnvironment {
        TranscriptEnvironment(model: model, projectHue: nil, liveThreadID: nil, calm: calm, compact: false,
                              openThread: nil, dynamicTypeSize: .large)
    }

    private func host(calm: Bool = true) -> (TranscriptController, UIWindow, UICollectionView) {
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 393, height: 800))
        let c = TranscriptController()
        window.rootViewController = c
        window.makeKeyAndVisible()
        c.loadViewIfNeeded()
        c.setEnvironment(environment(calm: calm))
        c.view.frame = window.bounds
        c.view.layoutIfNeeded()
        let cv = c.view.subviews.compactMap { $0 as? UICollectionView }.first!
        return (c, window, cv)
    }

    private var short: [TranscriptRow] { [.header(store), .footer(store)] }
    private var long: [TranscriptRow] { [.header(store), .loading(waiting: nil), .earlier(loading: false), .footer(store)] }

    /// The list's layout isn't up to date when rows come in: the collection view's own data was
    /// let go (`reloadData`) and no layout has run since. Batched against the rows it then
    /// counts, the update must still add up.
    @Test func rowsInWhileTheLayoutIsStale() {
        let (c, window, cv) = host()
        c.update(rows: short, generation: 1)
        cv.reloadData()
        c.update(rows: long, generation: 1)
        cv.layoutIfNeeded()
        #expect(cv.numberOfItems(inSection: 0) == 4)
        cv.reloadData()
        c.update(rows: short, generation: 1)
        cv.layoutIfNeeded()
        #expect(cv.numberOfItems(inSection: 0) == 2)
        _ = window
    }

    /// The same, with the layout invalidated rather than the data, and the swap of rows of the
    /// same count (one out, one in).
    @Test func rowsSwappedWhileTheLayoutIsInvalid() {
        let (c, window, cv) = host()
        c.update(rows: long, generation: 1)
        cv.collectionViewLayout.invalidateLayout()
        cv.setNeedsLayout()
        c.update(rows: [.header(store), .loading(waiting: nil), .footer(store)], generation: 1)
        cv.collectionViewLayout.invalidateLayout()
        c.update(rows: [.header(store), .earlier(loading: true), .footer(store)], generation: 1)
        cv.layoutIfNeeded()
        #expect(cv.numberOfItems(inSection: 0) == 3)
        _ = window
    }

    /// Off screen (the thread pushed away, the app in the background): updates still add up.
    @Test func rowsInWithNoWindow() {
        let c = TranscriptController()
        c.loadViewIfNeeded()
        c.setEnvironment(environment())
        c.update(rows: short, generation: 1)
        c.update(rows: long, generation: 1)
        c.update(rows: short, generation: 1)
        c.update(rows: long, generation: 1)
        let cv = c.view.subviews.compactMap { $0 as? UICollectionView }.first!
        cv.layoutIfNeeded()
        #expect(cv.numberOfItems(inSection: 0) == 4)
    }

    /// A panel over the composer takes room at the foot: the list goes to its new place on the
    /// panel's spring, or in one step where motion isn't wanted, and is at the latest either way.
    @Test(arguments: [true, false]) func aPanelMovesTheList(calm: Bool) async throws {
        let (c, window, cv) = host(calm: calm)
        c.update(rows: short, generation: 1)
        cv.layoutIfNeeded()
        /// At its place and staying there (the spring goes a little past it first). Other tests
        /// share the main thread, so it's given as long as it needs.
        func arrives(_ bottom: CGFloat) async throws -> Bool {
            var still = 0
            for _ in 0..<200 where still < 5 {
                still = abs(cv.contentOffset.y - (cv.contentSize.height + bottom - cv.bounds.height)) < 1 ? still + 1 : 0
                try await Task.sleep(for: .milliseconds(100))
            }
            return still == 5
        }
        c.setInsets(top: 0, bottom: 790)
        try #require(await arrives(790))
        let before = cv.contentOffset.y
        c.setInsets(top: 0, bottom: 910)
        let atOnce = cv.contentOffset.y - before
        #expect(calm || UIAccessibility.isReduceMotionEnabled ? abs(atOnce - 120) < 1 : abs(atOnce) < 1)
        #expect(try await arrives(910))
        // Back down, it stays until the panel's words are gone; with Reduce Motion too.
        let up = cv.contentOffset.y
        c.setInsets(top: 0, bottom: 790)
        #expect(abs(cv.contentOffset.y - up) < 1)
        #expect(try await arrives(790))
        _ = window
    }

    /// From many screens up, the way back to the latest is seen: it lands a screen short and goes
    /// the rest a frame at a time. Where motion isn't wanted it's there at once.
    @Test(arguments: [true, false]) func theLatestIsReachedFromFarUp(calm: Bool) async throws {
        let (c, window, cv) = host(calm: calm)
        let notes = (0..<200).map { n in
            TranscriptRow.block(BlockRow(block: Block(id: "n\(n)", itemID: "n\(n)", kind: .notice("Note \(n)"), version: 0, count: 1),
                                         threadID: "h:t1", projectName: "", expanded: false, folded: [], endsTurn: false, latest: false,
                                         busy: false, retryModels: [], toggle: {}, fold: { _ in }, act: { _ in }))
        }
        c.update(rows: [.header(store)] + notes + [.footer(store)], generation: 1)
        cv.layoutIfNeeded()
        func left() -> CGFloat { cv.contentSize.height + cv.adjustedContentInset.bottom - cv.bounds.height - cv.contentOffset.y }
        try #require(cv.contentSize.height > 4 * cv.bounds.height)
        c.pinned = false
        cv.contentOffset.y = 0
        cv.layoutIfNeeded()
        c.scrollToLatest(animated: true)
        cv.layoutIfNeeded()
        #expect(calm || UIAccessibility.isReduceMotionEnabled ? abs(left()) < 1 : abs(left() - cv.bounds.height) < 1)
        for _ in 0..<200 where abs(left()) >= 1 { try await Task.sleep(for: .milliseconds(50)) }
        #expect(abs(left()) < 1)
        #expect(c.pinned)
        _ = window
    }
}
