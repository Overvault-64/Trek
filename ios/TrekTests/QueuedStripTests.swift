import Foundation
import SwiftUI
import Testing
import UIKit
@testable import Trek

/// The rows of messages waiting to go: when each goes, and whose it is when the user didn't write it.
@MainActor
struct QueuedStripTests {
    @Test func aRowSaysWhoseItIsOrWhenItGoes() {
        let mine = QueuedMessage(text: "then the docs")
        #expect(QueuedStrip.caption(mine) == "Sends after this turn")
        let atReset = QueuedMessage(text: "then the docs", reset: true)
        #expect(QueuedStrip.caption(atReset) == "Sends when your limit resets")
        let theirs = QueuedMessage(text: "Skip the docs.", from: "Plan the release")
        #expect(QueuedStrip.caption(theirs) == "From Plan the release")
        let both = QueuedMessage(text: "Skip the docs.", reset: true, from: "Plan the release")
        #expect(QueuedStrip.caption(both) == "From Plan the release · Sends when your limit resets")
    }

    /// One waiting message takes a row's height; a dozen behind one long step take three rows'
    /// worth and scroll, so the prompt and the conversation keep their room.
    @Test func waitingMessagesNeverTakeMoreThanAFewRows() {
        func height(_ count: Int) -> CGFloat {
            let steers = (0..<count).map { Steer(text: "message \($0)", says: "Waiting for gh run watch 4711 to finish", sendNow: true) }
            let host = UIHostingController(rootView: SteersStrip(threadID: "t", steers: steers).environment(AppModel()))
            return host.sizeThatFits(in: CGSize(width: 390, height: CGFloat.greatestFiniteMagnitude)).height
        }
        let (one, two, many) = (height(1), height(2), height(12))
        #expect(one >= 44 && one < 70, "\(one)")
        #expect(two > one && two <= SteersStrip.tallest, "\(two)")
        #expect(many == SteersStrip.tallest, "\(many)")
    }

    @Test func aMessageInTheTurnSaysWhatItWaitsOnAndIsReadNowByItsWords() throws {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let json = #"{"text":"use the staging key","says":"Waiting for gh run watch 4711 to finish","send_now":true}"#
        let waits = try decoder.decode(Steer.self, from: Data(json.utf8))
        #expect(waits.says == "Waiting for gh run watch 4711 to finish" && waits.sendNow == true && waits.read == nil)
        let read = try decoder.decode(Steer.self, from: Data(#"{"text":"a","says":"Read","read":true}"#.utf8))
        #expect(read.read == true && read.sendNow == nil)

        func kind(_ m: ClientMessage) -> String? { (m.parityJSON["action"] as? [String: Any])?["kind"] as? String }
        let now = ClientMessage.queueSend(threadId: "t", index: 0, text: waits.text, waiting: true)
        #expect(kind(now) == "read_now" && now.parityJSON["text"] as? String == "use the staging key")
        #expect(kind(.queueSend(threadId: "t", index: 1, text: "then the docs")) == "send")
    }

    @Test func aComputerOnAnOlderTrekNamesNoSender() throws {
        let old = try JSONDecoder().decode(QueuedMessage.self, from: Data(#"{"text":"then the docs"}"#.utf8))
        #expect(old.from == nil && old.text == "then the docs")
        let new = try JSONDecoder().decode(QueuedMessage.self, from: Data(#"{"text":"Skip it","from":"Plan the release"}"#.utf8))
        #expect(new.from == "Plan the release")
    }
}
