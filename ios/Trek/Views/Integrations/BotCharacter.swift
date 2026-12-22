import SwiftUI

/// One of Trek's characters, standing for a bot: its picture says how the bot stands. At rest it
/// blinks and now and then glances aside, at the calm pace of the computer's Bots page; a change
/// of pose is soft; as it finishes it smiles for a moment.
///
/// It is still with Reduce Motion or Trek's own calm setting, while the app isn't in front, and
/// out of view. It holds its pictures only while it's in view (`BotPoseStore`), and every
/// character on screen moves on one clock (`BotClock`), not on a timer of its own.
struct BotCharacter: View {
    /// `BotCast.all` names those there are pictures of.
    var character: String
    var dressed = false
    var mood: BotMood = .idle
    /// Something new waits in its chat.
    var unread = 0
    /// The side of its square, in points.
    var size: CGFloat
    /// What sets its blinks apart from its neighbours': the bot's id.
    var id: String
    /// What VoiceOver says: the bot's name and how it stands. Nil beside text that says so already.
    var label: String?

    @State private var drawn: Drawn?
    @State private var held: Set<BotPoseKey> = []
    @State private var watched: UInt32?
    @State private var appeared = false
    @State private var inView = true
    /// Until when it smiles, on the clock's time.
    @State private var smilesUntil: TimeInterval?
    @Environment(\.scenePhase) private var phase
    @MotionAllowed private var motion

    private struct Drawn: Equatable {
        var key: BotPoseKey
        var picture: BotPicture
    }

    /// How long it smiles as its work is done, as on the computer.
    static let smile: TimeInterval = 3.2

    private var store: BotPoseStore { .shared }
    private var clock: BotClock { .shared }

    private var visible: Bool { appeared && inView }
    private var live: Bool { visible && phase == .active && motion }
    private var fit: CGFloat { BotCast.fit(character) }

    private var pose: BotPose {
        if mood == .happy, let smilesUntil {
            // Read, so the clock's word that the moment has passed draws this again.
            _ = clock.passed
            if clock.now() < smilesUntil { return .happy }
        }
        return .standing(mood: mood, unread: unread)
    }

    private func key(_ pose: BotPose) -> BotPoseKey {
        BotPoseKey(character: character, dressed: dressed, pose: pose, large: size * fit > 64)
    }

    private var wanted: BotPoseKey { key(pose) }
    /// Its eyes move: at rest, in view, in front, and allowed to.
    private var blinks: Bool { live && pose == .open && !store.eyesRest }

    /// The pictures it needs now: none out of view.
    private var needs: Set<BotPoseKey> {
        guard visible else { return [] }
        var keys: Set<BotPoseKey> = [wanted]
        if blinks { keys.formUnion([BotPose.blink, .left, .right].map { key($0) }) }
        return keys
    }

    var body: some View {
        ZStack {
            if let drawn {
                picture(drawn)
                    .id(drawn.key)
                    .transition(.asymmetric(insertion: .opacity.combined(with: .scale(scale: 0.96, anchor: BotCast.feet)),
                                            removal: .opacity))
            }
        }
        .frame(width: size, height: size)
        .scaleEffect(fit, anchor: BotCast.feet)
        .onAppear { appeared = true }
        .onDisappear(perform: leave)
        .onScrollVisibilityChange(threshold: 0.01) { inView = $0 }
        .onChange(of: needs, initial: true) { hold() }
        .onChange(of: store.pictures[wanted] != nil) { settle() }
        .onChange(of: blinks, initial: true) { watch() }
        .onChange(of: mood) { was, now in
            // It smiles when it turns happy in view, not for having been happy all along.
            if now == .happy, was != .happy, live {
                let until = clock.now() + Self.smile
                smilesUntil = until
                clock.wake(at: until)
            } else if now != .happy {
                smilesUntil = nil
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label ?? "")
        .accessibilityAddTraits(.isImage)
        .accessibilityHidden(label == nil)
    }

    private func picture(_ drawn: Drawn) -> some View {
        Image(uiImage: drawn.picture.image)
            .resizable()
            .interpolation(.high)
            .frame(width: size, height: size)
            .overlay(alignment: .topLeading) {
                if drawn.key.pose == .open, blinks, let eyes = clock.eyes[BotEyes.seed(id)], let patch = store.pictures[key(eyes)] {
                    Image(uiImage: patch.image)
                        .resizable()
                        .interpolation(.high)
                        .frame(width: patch.rect.width * size, height: patch.rect.height * size)
                        .offset(x: patch.rect.minX * size, y: patch.rect.minY * size)
                        // Eyes shut and open at once: a fade would be a ghost.
                        .transaction { $0.animation = nil }
                }
            }
    }

    /// Takes hold of the pictures it needs and lets go of the others.
    private func hold() {
        let needs = self.needs
        for key in needs.subtracting(held) { store.hold(key) }
        for key in held.subtracting(needs) { store.release(key) }
        held = needs
        if !visible { drawn = nil }
        settle()
    }

    /// Draws the pose it's in once its picture is decoded: softly, when something stood there.
    private func settle() {
        guard visible, drawn?.key != wanted, let picture = store.pictures[wanted] else { return }
        let next = Drawn(key: wanted, picture: picture)
        if drawn == nil || !live {
            drawn = next
        } else {
            withAnimation(.spring(duration: 0.45, bounce: 0.2)) { drawn = next }
        }
    }

    /// Joins the clock while its eyes move, and leaves it when they don't.
    private func watch() {
        let seed = blinks ? BotEyes.seed(id) : nil
        guard seed != watched else { return }
        if let watched { clock.unwatch(watched) }
        if let seed { clock.watch(seed) }
        watched = seed
    }

    private func leave() {
        appeared = false
        for key in held { store.release(key) }
        held = []
        drawn = nil
        if let watched { clock.unwatch(watched) }
        watched = nil
    }
}

extension BotCharacter {
    /// `bot`'s character, or nil when it has none this app can draw: a bot from another
    /// platform, or a character a newer computer names. Its own picture stands in then
    /// (`BotAvatar`).
    init?(_ bot: BotRow, size: CGFloat, spoken: Bool = true) {
        guard let look = bot.look, BotCast.all.contains(look.character) else { return nil }
        self.init(character: look.character, dressed: look.dressed == true, mood: look.mood, unread: bot.unread, size: size,
                  id: bot.id, label: spoken ? [bot.name, bot.words].filter { !$0.isEmpty }.joined(separator: ", ") : nil)
    }
}
