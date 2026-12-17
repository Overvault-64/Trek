import SwiftUI
import Testing
import UIKit
@testable import Trek

/// A page's full-length screenshot in an answer or a note. Fitted whole to the height a picture
/// may have there it was a strip at the left of an empty, full-width box (2026-12-16, with
/// 1440×8686 and 390×11716): now its top shows, readable, the border is the picture's, and opened
/// it's as wide as the screen and scrolls from its top.
@MainActor @Suite(.serialized)
struct LongPictureTests {
    private static let desktop = CGSize(width: 1440, height: 8686)
    private static let phonePage = CGSize(width: 390, height: 11716)
    private static let screen = CGSize(width: 1179, height: 2556)

    private func picture(_ size: CGSize, top: UIColor = .systemRed, rest: UIColor = .systemBlue) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        return UIGraphicsImageRenderer(size: size, format: format).image { ctx in
            rest.setFill()
            ctx.fill(CGRect(origin: .zero, size: size))
            top.setFill()
            ctx.fill(CGRect(x: 0, y: 0, width: size.width, height: size.width))
        }
    }

    // MARK: The rule

    @Test func aPagesScreenshotIsLongAndAPhonesScreenIsnt() {
        #expect(LongPicture.isLong(Self.desktop) && LongPicture.isLong(Self.phonePage))
        for size in [Self.screen, CGSize(width: 1440, height: 3200), CGSize(width: 904, height: 2316), CGSize(width: 2880, height: 1800)] {
            #expect(!LongPicture.isLong(size), "\(size)")
        }
        // A strip an older Trek sends isn't blown up.
        #expect(!LongPicture.isLong(CGSize(width: 170, height: 1024)))
        #expect(!LongPicture.isLong(.zero))
    }

    @Test func theBoxHugsThePicture() {
        let box = { LongPicture.box($0, long: $1, width: 353, tallest: 360) }
        #expect(box(Self.desktop, true) == CGSize(width: 353, height: 353))
        #expect(LongPicture.box(Self.desktop, long: true, width: 700, tallest: 360) == CGSize(width: 700, height: 360))
        // On an iPad, a phone's page is a point a pixel.
        #expect(LongPicture.box(Self.phonePage, long: true, width: 700, tallest: 360) == CGSize(width: 390, height: 360))
        // A phone's screen is whole, and its box is no wider than it.
        let whole = box(Self.screen, false)
        #expect(whole.height == 360 && abs(whole.width - 360 * 1179 / 2556) < 0.01)
        let wide = box(CGSize(width: 1280, height: 800), false)
        #expect(wide.width == 353 && abs(wide.height - 353 * 0.625) < 0.01)
    }

    // MARK: Drawn

    /// What `ShownPicture` takes up, offered a phone's column and any height.
    private func drawn(_ image: UIImage, long: Bool) -> CGSize {
        UIHostingController(rootView: ShownPicture(image: image, long: long, tallest: 360))
            .sizeThatFits(in: CGSize(width: 353, height: CGFloat.greatestFiniteMagnitude))
    }

    @Test func itsDrawnInThatBoxAndNoWider() {
        // The Mac sends the top alone.
        #expect(drawn(picture(CGSize(width: 1024, height: 1024)), long: true) == CGSize(width: 353, height: 353))
        let phone = drawn(picture(Self.screen), long: false)
        #expect(abs(phone.height - 360) < 1 && phone.width < 170, "an empty box: \(phone)")
    }

    @Test func whatShowsIsItsTop() throws {
        let image = picture(CGSize(width: 400, height: 2000))
        let renderer = ImageRenderer(content: ShownPicture(image: image, long: true, tallest: 360).frame(width: 353))
        renderer.scale = 1
        let shown = try #require(renderer.cgImage)
        #expect(shown.width == 353 && shown.height == 353)
        var pixel = [UInt8](repeating: 0, count: 4)
        let one = try #require(CGContext(data: &pixel, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
                                         space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        // A third of the way down, where nothing has faded: the top's red.
        one.draw(shown, in: CGRect(x: -176, y: -(353 - 118), width: 353, height: 353))
        #expect(pixel[0] > 180 && pixel[2] < 120, "\(pixel)")
    }

    // MARK: Opened

    private func viewer(_ image: UIImage, screen: CGSize = CGSize(width: 402, height: 874)) -> (ZoomableImage.Coordinator, UIScrollView, UIImageView) {
        let coordinator = ZoomableImage.Coordinator()
        let scroll = UIScrollView(frame: CGRect(origin: .zero, size: screen))
        let view = UIImageView(image: image)
        scroll.contentInsetAdjustmentBehavior = .never
        scroll.addSubview(view)
        scroll.delegate = coordinator
        coordinator.scroll = scroll
        coordinator.view = view
        coordinator.layout(scroll)
        return (coordinator, scroll, view)
    }

    @Test func openedItsAsWideAsTheScreenAndStartsAtItsTop() {
        let (coordinator, scroll, view) = viewer(picture(CGSize(width: 480, height: 2895)))
        #expect(view.frame.width == 402 && abs(view.frame.height - 402 * 2895 / 480) < 0.5)
        #expect(scroll.contentSize == view.frame.size)
        // Under the buttons, not behind them.
        #expect(scroll.contentInset.top >= 60 && scroll.contentOffset.y == -scroll.contentInset.top)
        // Where it was scrolled to is kept as the view updates...
        scroll.contentOffset.y = 900
        coordinator.layout(scroll)
        #expect(scroll.contentOffset.y == 900)
        // ...and turned, it's fitted afresh.
        scroll.frame.size = CGSize(width: 874, height: 402)
        coordinator.layout(scroll)
        #expect(view.frame.width == 480 && scroll.contentInset.left == 197, "a point a pixel, in the middle")
    }

    @Test func anyOtherPictureFillsTheScreenAsBefore() {
        let (_, scroll, view) = viewer(picture(CGSize(width: 590, height: 1278)))
        #expect(view.frame.size == scroll.bounds.size && scroll.contentSize == scroll.bounds.size)
        #expect(scroll.contentInset == .zero && scroll.contentOffset == .zero)
    }

    /// A pull of the finger straight down, as the recogniser asks about it.
    private final class Pull: UIPanGestureRecognizer {
        override func velocity(in view: UIView?) -> CGPoint { CGPoint(x: 0, y: 500) }
    }

    @Test func aPullClosesItOnlyFromItsTop() {
        let (coordinator, scroll, _) = viewer(picture(CGSize(width: 480, height: 2895)))
        let pull = Pull()
        scroll.addGestureRecognizer(pull)
        #expect(coordinator.gestureRecognizerShouldBegin(pull))
        scroll.contentOffset.y = 400
        #expect(!coordinator.gestureRecognizerShouldBegin(pull), "it scrolls back up first")
        scroll.contentOffset.y = -scroll.contentInset.top
        #expect(coordinator.gestureRecognizerShouldBegin(pull))
    }

    // MARK: Kept and asked for

    @Test func aLongOneIsKeptByItsWidth() {
        let page = picture(CGSize(width: 800, height: 4000))
        // By its longest side it would have been 410 across.
        #expect(Attachments.fitted(page, maxPx: 2048) === page)
        #expect(Attachments.fitted(page, maxPx: 400).size == CGSize(width: 400, height: 2000))
        // One too big to keep is made small enough.
        let big = Attachments.fitted(picture(CGSize(width: 1440, height: 8000)), maxPx: 2048)
        #expect(DecodedImageCache.decodedCost(big) <= Attachments.entryCap && big.size.width > 1000)
    }

    @Test func thePartIsAskedForAndAnOlderMacsAnswerIsRead() throws {
        let asked = [
            ClientMessage.media(threadId: "t", path: "a.png", maxPx: 1024, offset: 0, length: nil, long: .top),
            .attachment(threadId: "t", itemId: "i1", index: 0, maxPx: 480, long: .top),
            .noteAsset(noteId: "n", path: "attachments/a.png", maxPx: 1024, long: .top),
        ].map { $0.json(id: "1") }
        #expect(asked.allSatisfy { $0["long"] as? String == "top" && $0["max_px"] != nil })
        #expect(ClientMessage.attachment(threadId: "t", itemId: "i1", index: 0, maxPx: 2048, long: .whole).json(id: nil)["long"] as? String == "whole")
        #expect(ClientMessage.media(threadId: "t", path: "a.mov", maxPx: nil, offset: 0, length: 9).json(id: nil)["long"] == nil)

        func read(_ more: [String: Any]) throws -> ServerMessage {
            let reply: [String: Any] = ["type": "note_asset", "re": "1", "note_id": "n", "path": "attachments/a.png",
                                        "mime": "image/jpeg", "data": "AAAA", "width": 1024, "height": 1024]
            return try ServerMessage.decode(JSONSerialization.data(withJSONObject: reply.merging(more) { $1 }))
        }
        guard case .noteAsset(_, let before) = try read([:]), case .noteAsset(_, let now) = try read(["cut": true]) else {
            Issue.record("not a note's picture")
            return
        }
        #expect(before.cut == nil && now.cut == true)
    }
}
