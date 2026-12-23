import Foundation
import Observation

// Nothing is pushed for bots, so a Bots screen asks again while it's open: the list every 5 s,
// an open conversation every 3 s (every second while the bot is at it), and once after each send.
// One ask of a kind is on its way at a time: a slow answer is waited for, never piled on.

nonisolated enum BotPace {
    static let list: Duration = .seconds(5)
    /// `working`: the bot is at it, or words of the user's are still on their way.
    static func chat(working: Bool) -> Duration { .seconds(working ? 1 : 3) }
}

// MARK: A conversation, as held

/// The user's own copy of words on their way: drawn greyed until the computer has them, in
/// `messages` or in `unsent`.
nonisolated struct BotPending: Hashable, Identifiable {
    var id = UUID()
    var text: String
    var at: Int64
    /// The newest message held when it was sent: only what comes after can be this one.
    var after: String?
}

/// A conversation with a bot on another platform, put together from the pages the computer
/// sends: the newest again and again, and earlier ones as the user scrolls up.
nonisolated struct BotTranscript: Hashable {
    /// The computer's key for it: handed back as it is, never shown.
    var conversation: String?
    /// Oldest first.
    var messages: [BotMessage] = []
    /// There are earlier ones than the oldest held.
    var more = false
    var working = false
    var conversations: [BotConversation] = []
    var unsent: [BotUnsent] = []
    var cantSend: String?
    var pending: [BotPending] = []
    /// The messages and unsent entries that own copies were let go for, so the same words sent
    /// twice wait for two of them.
    fileprivate var claimed: Set<String> = []

    init(conversation: String? = nil, conversations: [BotConversation] = []) {
        (self.conversation, self.conversations) = (conversation, conversations)
    }

    /// The newest page. It stands from its first message on (a message can change or go); what's
    /// held from before that stays. A page that doesn't join what's held replaces it.
    mutating func take(_ page: BotChat) {
        if let first = page.messages.first, let i = messages.firstIndex(where: { $0.id == first.id }) {
            messages.replaceSubrange(i..., with: page.messages)
            if i == 0 { more = page.more }
        } else {
            messages = page.messages
            more = page.more
        }
        (conversation, working, cantSend) = (page.conversation, page.working, page.cantSend)
        (conversations, unsent) = (page.conversations, page.unsent)
        settle()
    }

    /// The page before `before`, when that's still the oldest held.
    mutating func take(earlier page: BotChat, before: String) {
        guard messages.first?.id == before else { return }
        let held = Set(messages.map(\.id))
        messages.insert(contentsOf: page.messages.filter { !held.contains($0.id) }, at: 0)
        more = page.more
    }

    /// The user's own copy of `text`, as it goes.
    @discardableResult
    mutating func sending(_ text: String, at: Int64) -> BotPending.ID {
        let copy = BotPending(text: text, at: at, after: messages.last?.id)
        pending.append(copy)
        return copy.id
    }

    /// It didn't go: the words are back in the box.
    mutating func drop(_ id: BotPending.ID) {
        pending.removeAll { $0.id == id }
    }

    /// Lets go of each own copy the computer now has: as one of the user's messages after the
    /// one that was newest when it went, or as an unsent entry.
    private mutating func settle() {
        var claimed = self.claimed.intersection(messages.map(\.id) + unsent.map(\.id))
        var waiting: [BotPending] = []
        for copy in pending {
            let from = copy.after.flatMap { after in messages.firstIndex { $0.id == after } }.map { $0 + 1 } ?? 0
            if let m = messages[from...].first(where: { $0.from == .you && !claimed.contains($0.id) && Self.same($0, copy.text) }) {
                claimed.insert(m.id)
            } else if let u = unsent.first(where: { !claimed.contains($0.id) && Self.words($0.text) == Self.words(copy.text) }) {
                claimed.insert(u.id)
            } else {
                waiting.append(copy)
            }
        }
        (self.claimed, pending) = (claimed, waiting)
    }

    private static func words(_ text: String) -> String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// A long message comes back cut, so its start is compared.
    private static func same(_ message: BotMessage, _ text: String) -> Bool {
        let (theirs, mine) = (words(message.text), words(text))
        return message.cut == true ? theirs.prefix(256) == mine.prefix(256) : theirs == mine
    }
}

// MARK: The list

/// A computer's bots while the list is on screen.
@Observable
final class BotsFeed {
    let link: HostLink
    private(set) var list: BotsList?
    var order: BotsOrder { BotsOrder(list?.bots ?? []) }

    @ObservationIgnored private var asking = false
    @ObservationIgnored private var again = false
    /// Counts what's known: an answer asked for before an action's is older than it, and dropped.
    @ObservationIgnored private var known = 0
    @ObservationIgnored private var askedAt: ContinuousClock.Instant?

    init(link: HostLink) { self.link = link }

    /// Asks now and every 5 s, until the screen's task ends. A first ask that failed waits for
    /// Try again or the connection (`link.unanswered`), rather than failing over and over. Two
    /// screens up at once (the list, and a chat that is the list) ask no more often than one.
    func run(_ model: AppModel) async {
        while !Task.isCancelled {
            let recent = askedAt.map { ContinuousClock.now - $0 < BotPace.list * 0.8 } ?? false
            if !recent, list != nil || link.unanswered[.bots] == nil { ask(model) }
            try? await Task.sleep(for: BotPace.list)
        }
    }

    /// `after`: something changed, so an ask already on its way is followed by another.
    func ask(_ model: AppModel, after change: Bool = false) {
        guard !asking else {
            if change { again = true }
            return
        }
        asking = true
        askedAt = .now
        let asked = known
        model.request(.bots, on: link) { [weak self] reply in
            guard let self else { return }
            asking = false
            // Set only when something changed: every screen that shows a bot reads this.
            if case .bots(_, let list) = reply, asked == known, self.list != list { self.list = list }
            if again {
                again = false
                ask(model)
            }
        }
    }

    /// What an action answered with (a pause, a removal, a new bot).
    func take(_ list: BotsList) {
        known += 1
        self.list = list
    }
}

// MARK: An open conversation

/// A conversation with a bot on another platform while it's on screen. One of Trek's own bots
/// talks in a thread, which is live by itself.
@Observable
final class BotChatFeed {
    let link: HostLink
    let botId: String
    private(set) var chat = BotTranscript()
    /// The first page came.
    private(set) var loaded = false
    /// Why the last ask failed. Gone with the next answer.
    private(set) var failure: String?
    /// The computer doesn't have this bot any more.
    private(set) var gone = false
    private(set) var fetchingEarlier = false
    /// The unsent entries dealt with here: named to the computer until it lets them go.
    private(set) var taken: Set<String> = []
    /// Words the computer refused or never had: it keeps none of them, so they're kept here, in
    /// the chat, until they're sent again or put back in the box.
    private(set) var stuck: [BotUnsent] = []

    // A bot can have several recipients. Keep only their local work while away, and
    // fetch the messages afresh on return. A late refusal belongs to the original chat.
    private struct Outbox {
        var pending: [BotPending] = []
        var claimed: Set<String> = []
        var stuck: [BotUnsent] = []
        var taken: Set<String> = []
    }
    @ObservationIgnored private var away: [String: Outbox] = [:]

    /// What the computer took and that didn't go, and still wants the user.
    var unsent: [BotUnsent] { chat.unsent.filter { !taken.contains($0.id) } }
    /// Everything that didn't go, oldest first: each stays in the chat with a way to send it again.
    var undelivered: [BotUnsent] { (unsent + stuck).sorted { $0.at < $1.at } }
    var pace: Duration { BotPace.chat(working: chat.working || !chat.pending.isEmpty) }

    @ObservationIgnored private var asking = false
    @ObservationIgnored private var again = false
    /// Counts the conversations opened: an answer for an earlier one is dropped.
    @ObservationIgnored private var opened = 0
    @ObservationIgnored private var inFront = false
    /// The newest message the computer was told is seen.
    @ObservationIgnored private var seenUpTo: String?
    @ObservationIgnored private var marking: String?

    init(link: HostLink, botId: String) {
        self.link = link
        self.botId = botId
    }

    /// Asks now and at the chat's pace, until the screen's task ends or the bot is gone.
    func run(_ model: AppModel) async {
        while !Task.isCancelled, !gone {
            ask(model)
            try? await Task.sleep(for: pace)
        }
    }

    /// `after`: something changed (words went), so an ask already on its way is followed by another.
    func ask(_ model: AppModel, after change: Bool = false) {
        guard !gone else { return }
        guard !asking else {
            if change { again = true }
            return
        }
        asking = true
        let asked = opened
        let conversation = chat.conversation
        model.botChat(botId, conversation: conversation, on: link) { [weak self] result in
            guard let self else { return }
            asking = false
            if asked == opened { heard(result, of: conversation, model) }
            if again, !gone {
                again = false
                ask(model)
            }
        }
    }

    private func heard(_ result: Result<BotChat, BotRefusal>, of conversation: String?, _ model: AppModel) {
        switch result {
        case .success(let page):
            // A new chat can get its first key while its first message is still pending.
            // Only replace that transcript when returning to a chat we already left.
            let returning = page.conversation.flatMap { away[$0] } != nil
            if chat.conversation != page.conversation, chat.conversation != nil || returning {
                switchTo(page.conversation)
            }
            chat.take(page)
            (loaded, failure) = (true, nil)
            taken.formIntersection(page.unsent.map(\.id))
            seen(model)
        case .failure(let no) where no.code == .notFound && conversation != nil:
            // The computer's key for a chat is good until Trek quits there: its standing one again.
            switchTo(nil)
            again = true
        case .failure(let no) where no.code == .notFound:
            (gone, failure) = (true, no.message)
        case .failure(let no):
            failure = no.message
        }
    }

    /// The page before the oldest message held, as the user scrolls up.
    func earlier(_ model: AppModel) {
        guard chat.more, !fetchingEarlier, let oldest = chat.messages.first?.id else { return }
        fetchingEarlier = true
        let asked = opened
        model.botChat(botId, conversation: chat.conversation, before: oldest, on: link) { [weak self] result in
            guard let self, asked == opened else { return }
            fetchingEarlier = false
            if case .success(let page) = result { chat.take(earlier: page, before: oldest) }
        }
    }

    /// Another of the bot's conversations, by its key from `chat.conversations`.
    func open(_ conversation: String, _ model: AppModel) {
        guard conversation != chat.conversation else { return }
        switchTo(conversation)
        ask(model, after: true)
    }

    private func switchTo(_ conversation: String?) {
        opened += 1
        if let current = chat.conversation, !chat.pending.isEmpty || !stuck.isEmpty || !taken.isEmpty {
            away[current] = Outbox(pending: chat.pending, claimed: chat.claimed, stuck: stuck, taken: taken)
        }
        let local = conversation.flatMap { away.removeValue(forKey: $0) } ?? Outbox()
        chat = BotTranscript(conversation: conversation, conversations: chat.conversations)
        (chat.pending, chat.claimed) = (local.pending, local.claimed)
        (stuck, taken) = (local.stuck, local.taken)
        marking = nil
        (loaded, failure, fetchingEarlier, seenUpTo) = (false, nil, false, nil)
    }

    /// Sends `text` to the conversation on screen, with the user's own copy shown until the
    /// computer has it. When it isn't known to have gone, the words stay in the chat (`stuck`)
    /// with why, and `refused` hears why too.
    func send(_ text: String, name: String, _ model: AppModel, refused: @escaping (String) -> Void = { _ in }) {
        let at = RemoteCard.nowMs()
        let conversation = chat.conversation
        let copy = chat.sending(text, at: at)
        let asked = opened
        model.sendToBot(botId, name: name, conversation: chat.conversation, text: text, on: link) { [weak self] result in
            guard let self else { return }
            switch result {
            case .success:
                if asked == opened { ask(model, after: true) }
            case .failure(let no):
                let failed = BotUnsent(id: "here-\(UUID().uuidString)", text: text, why: no.message, at: at)
                if let conversation, conversation != chat.conversation {
                    guard var box = away[conversation], let i = box.pending.firstIndex(where: { $0.id == copy }) else { return }
                    box.pending.remove(at: i)
                    box.stuck.append(failed)
                    away[conversation] = box
                    return
                }
                // A poll may already have matched this send, even if its reply timed out.
                guard chat.pending.contains(where: { $0.id == copy }) else { return }
                chat.drop(copy)
                stuck.append(failed)
                refused(no.message)
                // It may have gone all the same: the chat says so before it's sent twice.
                if no.code.unsure, asked == opened { ask(model, after: true) }
            }
        }
    }

    /// The chat came to the front, or left it. In front, what arrives is seen.
    func front(_ inFront: Bool, _ model: AppModel) {
        self.inFront = inFront
        seen(model)
    }

    /// An unsent entry is dealt with (its words are back in the box, or went again): the computer
    /// lets it go once it's told. One kept only here just goes.
    func take(_ entry: BotUnsent, _ model: AppModel) {
        if let i = stuck.firstIndex(where: { $0.id == entry.id }) {
            stuck.remove(at: i)
            return
        }
        taken.insert(entry.id)
        model.botSeen(botId, conversation: chat.conversation, taken: taken.sorted(), on: link)
    }

    /// Sends what didn't go once more.
    func again(_ entry: BotUnsent, name: String, _ model: AppModel) {
        take(entry, model)
        send(entry.text, name: name, model)
    }

    private func seen(_ model: AppModel) {
        guard inFront, loaded else { return }
        let newest = chat.messages.last?.id
        guard (newest != seenUpTo && newest != marking) || !taken.isEmpty else { return }
        let asked = opened
        marking = newest
        model.botSeen(botId, conversation: chat.conversation, taken: taken.sorted(), on: link) { [weak self] accepted in
            guard let self, asked == opened, marking == newest else { return }
            marking = nil
            if accepted { seenUpTo = newest }
        }
    }
}
