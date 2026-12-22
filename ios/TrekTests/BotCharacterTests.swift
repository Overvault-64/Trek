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

    @Test func aStartersNumberNamesTheCharacterItsBotWillBe() {
        // The computer's own order, dressed for the first eight (`Avatar::look` there).
        #expect(BotCast.of(pal: 1)?.character == "kitten" && BotCast.of(pal: 1)?.dressed == true)
        #expect(BotCast.of(pal: 8)?.character == "fox" && BotCast.of(pal: 6)?.character == "bear")
        #expect(BotCast.of(pal: 14)?.character == "bear" && BotCast.of(pal: 14)?.dressed == false)
        #expect(BotCast.of(pal: 0) == nil && BotCast.of(pal: 17) == nil)
    }

    @Test func aBotWithoutACharacterHereKeepsItsOwnPicture() throws {
        let link = HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: "Studio", hostId: "studio",
                                              transport: .tls(.full(String(repeating: "ab", count: 32)))), backend: RecordingBackend())
        func bot(_ look: BotLook?) -> BotRow {
            BotRow(id: "b1", name: "Lead", platform: "trek", state: .working, words: "Working", on: true, unread: 2, look: look)
        }
        let fox = BotLook(character: "fox", dressed: true, wears: "Beanie", mood: .working)
        let drawn = try #require(BotCharacter(bot(fox), link: link, size: 56).figure)
        #expect(drawn.character == "fox" && drawn.dressed && drawn.mood == .working && drawn.unread == 2 && drawn.id == "b1")
        #expect(drawn.label == "Lead, Working" && !drawn.lively, "a row stands still but for its eyes")
        #expect(BotCharacter(bot(fox), link: link, size: 54, lively: true).figure?.lively == true)
        #expect(BotCharacter(bot(BotLook(character: "fox", mood: .idle)), link: link, size: 56, spoken: false).figure?.label == nil)
        // A character a newer computer names, and a bot from another platform: the same view
        // draws the picture the computer sends.
        #expect(BotCharacter(bot(BotLook(character: "owl", mood: .idle)), link: link, size: 56).figure == nil)
        #expect(BotCharacter(bot(nil), link: link, size: 56).figure == nil)
    }

    // MARK: A row that comes back, and a big character's moves

    @Test func aRowThatComesBackHasHowItLastStood() async throws {
        let store = BotPoseStore.shared
        let asleep = BotPoseKey(character: "frog", dressed: true, pose: .asleep, large: false)
        store.hold(asleep)
        for _ in 0..<400 where store.pictures[asleep] == nil { try await Task.sleep(for: .milliseconds(10)) }
        let picture = try #require(store.pictures[asleep])
        store.release(asleep)
        #expect(store.pictures[asleep] == nil, "nobody draws it: it isn't held decoded")
        // The row comes back, in whatever pose: it has that picture to draw until its own is read.
        let back = BotPoseKey(character: "frog", dressed: true, pose: .open, large: false)
        #expect(store.last(for: back)?.key == asleep && store.last(for: back)?.picture == picture)
        #expect(picture.image.cgImage?.width == 192)
        // Not in other clothes, not another character, and not for a big one.
        #expect(store.last(for: BotPoseKey(character: "frog", dressed: false, pose: .open, large: false)) == nil)
        #expect(store.last(for: BotPoseKey(character: "owl", dressed: true, pose: .open, large: false)) == nil)
        #expect(store.last(for: BotPoseKey(character: "frog", dressed: true, pose: .asleep, large: true)) == nil)
    }

    @Test func aBigOneBreathesAtTheComputersPace() {
        let calm = BotBreath.of(.open)
        #expect(calm == BotBreath(rate: 1.9, depth: 0.012) && calm == .of(.needsYou) && calm == .of(.thinking))
        // A breath out and in takes about 3.3 s; slower and deeper asleep, quicker at work.
        #expect(abs(calm.half * 2 - 3.307) < 0.001)
        #expect(BotBreath.of(.asleep) == BotBreath(rate: 1.3, depth: 0.015))
        #expect(BotBreath.of(.busy) == BotBreath(rate: 3.6, depth: 0.012))
    }

    @Test func theWaveLeansLessEachTimeAndEndsUpright() {
        let leans = BotWave.leans
        #expect(leans.count == 73 && leans.first == 0 && leans.last == 0)
        // Never further than the room a raised paw has, and furthest at the start.
        let furthest = leans.map(abs).max() ?? 0
        #expect(furthest > 0.04 && furthest < 0.052)
        #expect(leans.firstIndex { abs($0) == furthest }.map { $0 < 10 } == true)
        // To one side, then the other.
        #expect(leans.contains { $0 > 0.02 } && leans.contains { $0 < -0.02 })
        // No step is a jump: under two points at a bot's page size.
        #expect(zip(leans, leans.dropFirst()).allSatisfy { abs($0 - $1) * 124 < 2 })
        #expect(BotWave.lean(at: -1) == 0 && BotWave.lean(at: BotWave.seconds + 1) == 0)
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
        clock.wake(at: t + BotFigure.smile)
        let wait = try #require(clock.step())
        #expect(abs(wait - BotFigure.smile - 0.002) < 0.0001 && clock.passed == 0)
        t += BotFigure.smile + 0.002
        #expect(clock.step() == nil && clock.passed == 1)
        #expect(clock.step() == nil && clock.passed == 1)
    }
}
