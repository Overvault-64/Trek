import Foundation
import Testing
import UIKit
@testable import Trek

/// Trek's characters on the phone: every picture is in the app and decodes at the size it's drawn,
/// the eyes are cut to what they cover, a bot's mood picks its pose, the eyes keep the calm pace
/// of the computer's Bots page, and one clock serves every character that watches it.
@MainActor
struct BotCharacterTests {
    // MARK: The pictures

    @Test func everyPictureIsInTheApp() {
        for who in BotCast.all {
            for dressed in [false, true] {
                for pose in BotPose.allCases {
                    let key = BotPoseKey(character: who, dressed: dressed, pose: pose, large: true)
                    let url = Bundle.main.url(forResource: key.file, withExtension: "webp")
                        ?? Bundle.main.url(forResource: key.file, withExtension: "webp", subdirectory: "Bots")
                    #expect(url != nil, "\(key.file).webp")
                }
            }
        }
        #expect(BotPose.allCases.count == 11)
    }

    @Test func aPictureIsDecodedAtTheSizeItIsDrawn() throws {
        let whole = CGRect(x: 0, y: 0, width: 1, height: 1)
        let large = try #require(BotPoseStore.decode(BotPoseKey(character: "bear", dressed: true, pose: .open, large: true)))
        #expect(large.image.cgImage?.width == 384 && large.image.cgImage?.height == 384 && large.rect == whole)
        // The fox is drawn a tenth larger, and has the pixels for it.
        let fox = try #require(BotPoseStore.decode(BotPoseKey(character: "fox", dressed: false, pose: .busy, large: true)))
        #expect(fox.image.cgImage?.width == 416)
        #expect(BotCast.fit("fox") * 124 * 3 <= 416)
        // A row's needs a quarter of the memory.
        let row = try #require(BotPoseStore.decode(BotPoseKey(character: "bear", dressed: true, pose: .open, large: false)))
        #expect(row.image.cgImage?.width == 192 && row.rect == whole)
        // A character this app has no picture of.
        #expect(BotPoseStore.decode(BotPoseKey(character: "owl", dressed: false, pose: .open, large: true)) == nil)
    }

    /// The eyes are a small picture and where it goes, not a canvas the size of the character.
    @Test func theEyesAreCutToWhatTheyCover() throws {
        for who in BotCast.all {
            for pose in [BotPose.blink, .left, .right] {
                let eyes = try #require(BotPoseStore.decode(BotPoseKey(character: who, dressed: true, pose: pose, large: true)))
                let canvas: CGFloat = who == "fox" ? 416 : 384
                #expect(eyes.rect.minX > 0 && eyes.rect.minY > 0 && eyes.rect.maxX < 1 && eyes.rect.maxY < 1, "\(who) \(pose)")
                // In the upper part of the picture, and far smaller than it.
                #expect(eyes.rect.maxY < 0.7 && eyes.rect.width * eyes.rect.height < 0.25, "\(who) \(pose)")
                let width = try #require(eyes.image.cgImage?.width)
                #expect(abs(CGFloat(width) - eyes.rect.width * canvas) < 1, "\(who) \(pose)")
            }
        }
    }

    // MARK: The pose for a bot

    @Test func aBotsMoodPicksItsPose() {
        #expect(BotPose.standing(mood: .idle, unread: 0) == .open)
        #expect(BotPose.standing(mood: .thinking, unread: 0) == .thinking)
        #expect(BotPose.standing(mood: .working, unread: 2) == .busy)
        #expect(BotPose.standing(mood: .alert, unread: 1) == .needsYou)
        #expect(BotPose.standing(mood: .sad, unread: 0) == .sad)
        #expect(BotPose.standing(mood: .resting, unread: 3) == .asleep)
        // Something new and nothing else going on: it holds it out, finished or not.
        #expect(BotPose.standing(mood: .idle, unread: 1) == .delivering)
        #expect(BotPose.standing(mood: .happy, unread: 1) == .delivering)
        // A smile is a moment as the mood turns, not how it stands.
        #expect(BotPose.standing(mood: .happy, unread: 0) == .open)
    }

    @Test func aBotWithoutACharacterHereKeepsItsOwnPicture() throws {
        func bot(_ look: BotLook?) -> BotRow {
            BotRow(id: "b1", name: "Lead", platform: "trek", state: .working, words: "Working", on: true, unread: 2, look: look)
        }
        let drawn = try #require(BotCharacter(bot(BotLook(character: "fox", dressed: true, wears: "Beanie", mood: .working)), size: 56))
        #expect(drawn.character == "fox" && drawn.dressed && drawn.mood == .working && drawn.unread == 2 && drawn.id == "b1")
        #expect(drawn.label == "Lead, Working")
        #expect(BotCharacter(bot(BotLook(character: "fox", mood: .idle)), size: 56, spoken: false)?.label == nil)
        // A character a newer computer names, and a bot from another platform.
        #expect(BotCharacter(bot(BotLook(character: "owl", mood: .idle)), size: 56) == nil)
        #expect(BotCharacter(bot(nil), size: 56) == nil)
    }

    // MARK: The eyes' pace

    /// What the eyes do through stretch `slot`, read every 10 ms: each run of one pose, with how long it lasts.
    private func runs(seed: UInt32, slot: Int) -> [(pose: BotPose, seconds: Double)] {
        var out: [(pose: BotPose, seconds: Double)] = []
        let start = Double(slot) * BotEyes.stretch
        for i in 0..<640 {
            let pose = BotEyes.at(start + Double(i) * 0.01 + 0.005, seed: seed).pose
            if out.last?.pose == pose { out[out.count - 1].seconds += 0.01 } else { out.append((pose, 0.01)) }
        }
        return out
    }

    @Test func atRestItBlinksEveryFewSecondsAndGlancesNowAndThen() {
        var glances = 0
        let stretches = 400
        for slot in 0..<stretches {
            let seed = BotEyes.seed("bot-\(slot % 5)")
            let acts = runs(seed: seed, slot: slot).filter { $0.pose != .open }
            let blinks = acts.filter { $0.pose == .blink }
            let asides = acts.filter { $0.pose == .left || $0.pose == .right }
            #expect(blinks.count == 1 || blinks.count == 2, "stretch \(slot)")
            #expect(blinks.allSatisfy { $0.seconds > 0.1 && $0.seconds < 0.16 }, "stretch \(slot)")
            #expect(asides.count <= 1, "stretch \(slot)")
            // A glance is held: 1.6 to 2.4 s.
            #expect(asides.allSatisfy { $0.seconds > 1.55 && $0.seconds < 2.45 }, "stretch \(slot)")
            glances += asides.count
        }
        // About one stretch in four.
        #expect(glances > stretches / 8 && glances < stretches * 3 / 8)
    }

    @Test func theEyesAreTheSameOnEveryReadAndEachCharactersOwn() {
        let (a, b) = (BotEyes.seed("bot-lead"), BotEyes.seed("bot-tg"))
        #expect(a != b && a == BotEyes.seed("bot-lead"))
        var apart = 0
        for i in 0..<2000 {
            let t = Double(i) * 0.05
            let first = BotEyes.at(t, seed: a)
            #expect(first.pose == BotEyes.at(t, seed: a).pose)
            // It says how long the eyes stay as they are: just before then they still are.
            #expect(first.until > 0)
            #expect(BotEyes.at(t + first.until - 0.0005, seed: a).pose == first.pose)
            if first.pose != BotEyes.at(t, seed: b).pose { apart += 1 }
        }
        #expect(apart > 100, "two characters side by side don't move together")
    }

    // MARK: One clock

    @Test func oneClockKeepsEveryWatchersEyes() throws {
        let clock = BotClock()
        var t = 0.0
        clock.now = { t }
        #expect(clock.step() == nil, "with nobody watching it doesn't run")

        let (a, b) = (BotEyes.seed("bot-lead"), BotEyes.seed("bot-tg"))
        clock.watch(a)
        clock.watch(b)
        // A moment when the first has its eyes shut.
        t = try #require((0..<640).map { Double($0) * 0.01 + 0.005 }.first { BotEyes.at($0, seed: a).pose == .blink })
        let wait = try #require(clock.step())
        #expect(clock.eyes[a] == .blink)
        #expect(clock.eyes[b] == (BotEyes.at(t, seed: b).pose == .open ? nil : BotEyes.at(t, seed: b).pose))
        // It sleeps until the first of them changes, and no longer.
        let soonest = min(BotEyes.at(t, seed: a).until, BotEyes.at(t, seed: b).until)
        #expect(abs(wait - soonest - 0.002) < 0.0001)

        clock.unwatch(a)
        #expect(clock.eyes[a] == nil)
        clock.unwatch(b)
        #expect(clock.step() == nil)
    }

    @Test func aMomentAskedForIsSaidOnce() throws {
        let clock = BotClock()
        var t = 10.0
        clock.now = { t }
        clock.wake(at: t + BotCharacter.smile)
        let wait = try #require(clock.step())
        #expect(abs(wait - BotCharacter.smile - 0.002) < 0.0001 && clock.passed == 0)
        t += BotCharacter.smile + 0.002
        #expect(clock.step() == nil && clock.passed == 1)
        #expect(clock.step() == nil && clock.passed == 1)
    }
}
