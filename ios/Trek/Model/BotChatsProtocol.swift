import Foundation

// Bots as chats (feature `bot_chats`; `crates/trek-remote/src/protocol/bot_chats.rs`): what each
// bot of `bots` said last and is doing, a conversation with a bot on another platform in pages,
// writing to a bot, what was seen, and a bot's page to read. One of Trek's own bots talks in
// threads, which this app already has.
//
// Everything here may be missing from a computer's answer and reads as "not known". What a bot
// or a person elsewhere wrote is plain text: shown as text, never as markup or as a link that
// opens by itself. Times are milliseconds since 1970.

// MARK: On each bot of `bots`

/// The newest thing said in a bot's chat, one line.
nonisolated struct BotLast: Decodable, Hashable {
    /// Empty when only a file was sent.
    var text: String
    var at: Int64
    /// The user said it.
    var mine: Bool?
    /// Who did, when it's someone else in the chat.
    var name: String?
}

/// How one of Trek's characters feels, which is how its bot stands.
nonisolated enum BotMood: String, LenientEnum {
    case idle, thinking, working, happy, sad
    /// It needs the user.
    case alert
    /// Paused.
    case resting
    static var fallback: BotMood { .idle }
}

/// Trek's character for a bot. Its pictures are the app's own: none is sent.
nonisolated struct BotLook: Decodable, Hashable {
    /// `kitten bunny axolotl yeti frog bear dragon fox`; a newer computer may name another.
    var character: String
    /// It wears its own thing, named by `wears`.
    var dressed: Bool?
    var wears: String?
    var mood: BotMood
}

// MARK: A conversation (`bot_chat`)

nonisolated enum BotWriter: String, LenientEnum {
    case you, bot
    /// Someone else in a chat app, named by the message's `name`.
    case person
    static var fallback: BotWriter { .bot }
}

nonisolated struct BotMessage: Decodable, Hashable, Identifiable {
    /// Also what `before` takes for the page before it.
    var id: String
    var from: BotWriter
    var name: String?
    var text: String
    /// There was more than the computer sends.
    var cut: Bool?
    var at: Int64
    /// Names only: the files aren't on the computer.
    var files: [String]?
}

nonisolated struct BotConversation: Decodable, Hashable, Identifiable {
    /// A key the computer made for the chat: handed back as it is, never shown.
    var id: String
    /// Empty when nobody but the user and the bot wrote in it.
    var title: String?
    var at: Int64
    /// Someone there waits for a reply.
    var waits: Bool?
}

/// Words sent from a phone to this chat that the computer took and that didn't go, with why. It
/// stays until a phone names it in `bot_seen`'s `taken`.
nonisolated struct BotUnsent: Decodable, Hashable, Identifiable {
    var id: String
    var text: String
    var why: String
    var at: Int64
}

/// The reply to `bot_chat`: a page of a conversation, oldest first.
nonisolated struct BotChat: Decodable, Hashable {
    var botId: String
    /// The conversation this page is of. Good until Trek quits on the computer: after
    /// `not_found`, `bot_chat` is asked again without one.
    var conversation: String?
    var messages: [BotMessage] = []
    /// There are earlier ones.
    var more = false
    /// A message is on its way, or the bot is at it.
    var working = false
    /// Only when there's more than one, newest first.
    var conversations: [BotConversation] = []
    var unsent: [BotUnsent] = []
    /// Why the box is off. None: it can be written to.
    var cantSend: String?

    private enum CodingKeys: String, CodingKey {
        case botId, conversation, messages, more, working, conversations, unsent, cantSend
    }

    init(botId: String, conversation: String? = nil, messages: [BotMessage] = [], more: Bool = false, working: Bool = false,
         conversations: [BotConversation] = [], unsent: [BotUnsent] = [], cantSend: String? = nil) {
        (self.botId, self.conversation, self.messages, self.more) = (botId, conversation, messages, more)
        (self.working, self.conversations, self.unsent, self.cantSend) = (working, conversations, unsent, cantSend)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        botId = try c.decode(String.self, forKey: .botId)
        conversation = try c.decodeIfPresent(String.self, forKey: .conversation)
        messages = (try c.decodeIfPresent(Lossy<BotMessage>.self, forKey: .messages))?.elements ?? []
        more = try c.decodeIfPresent(Bool.self, forKey: .more) ?? false
        working = try c.decodeIfPresent(Bool.self, forKey: .working) ?? false
        conversations = (try c.decodeIfPresent(Lossy<BotConversation>.self, forKey: .conversations))?.elements ?? []
        unsent = (try c.decodeIfPresent(Lossy<BotUnsent>.self, forKey: .unsent))?.elements ?? []
        cantSend = try c.decodeIfPresent(String.self, forKey: .cantSend)
    }
}

// MARK: A bot's page (`bot_page`)

/// One of a bot's tasks: opened as a thread.
nonisolated struct BotThread: Decodable, Hashable, Identifiable {
    /// As the computer names it (`HostLink.qualified` makes it this app's).
    var threadId: String
    var title: String
    var at: Int64
    /// How it ended, on one line: the start of its answer, or why it stopped; else how it stands.
    var words: String?
    /// It stopped before it was done.
    var failed: Bool?
    var id: String { threadId }
}

/// A line of a bot's activity, as the computer lists it. Text only: it names no thread.
nonisolated struct BotDid: Decodable, Hashable {
    var at: Int64
    var text: String
    var failed: Bool?
}

/// How much one of Trek's own bots asks, and what it was given.
nonisolated struct BotMay: Decodable, Hashable {
    var level: String
    /// The computer's own words for `level`.
    var words: String
    /// The connections it was given.
    var uses: [String]?
    /// What it starts work on by itself.
    var starts: [String]?
}

nonisolated struct BotNote: Decodable, Hashable {
    var text: String
    var at: Int64
    var pinned: Bool?
}

/// The reply to `bot_page`. All of it is to read: changing any of it stays on the computer.
nonisolated struct BotPage: Decodable, Hashable {
    var botId: String
    var instructions = ""
    /// Its tasks, newest first.
    var threads: [BotThread] = []
    /// Newest first.
    var did: [BotDid] = []
    var schedule: String?
    var nextRun: Int64?
    var lastRun: Int64?
    var routine = ""
    /// Only for Trek's own bots.
    var may: BotMay?
    /// Pinned first, then newest.
    var memory: [BotNote] = []

    private enum CodingKeys: String, CodingKey {
        case botId, instructions, threads, did, schedule, nextRun, lastRun, routine, may, memory
    }

    init(botId: String, instructions: String = "", threads: [BotThread] = [], did: [BotDid] = [], schedule: String? = nil,
         nextRun: Int64? = nil, lastRun: Int64? = nil, routine: String = "", may: BotMay? = nil, memory: [BotNote] = []) {
        (self.botId, self.instructions, self.threads, self.did, self.schedule) = (botId, instructions, threads, did, schedule)
        (self.nextRun, self.lastRun, self.routine, self.may, self.memory) = (nextRun, lastRun, routine, may, memory)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        botId = try c.decode(String.self, forKey: .botId)
        instructions = try c.decodeIfPresent(String.self, forKey: .instructions) ?? ""
        threads = (try c.decodeIfPresent(Lossy<BotThread>.self, forKey: .threads))?.elements ?? []
        did = (try c.decodeIfPresent(Lossy<BotDid>.self, forKey: .did))?.elements ?? []
        schedule = try c.decodeIfPresent(String.self, forKey: .schedule)
        nextRun = try c.decodeIfPresent(Int64.self, forKey: .nextRun)
        lastRun = try c.decodeIfPresent(Int64.self, forKey: .lastRun)
        routine = try c.decodeIfPresent(String.self, forKey: .routine) ?? ""
        // What it may do in a shape this app doesn't know doesn't lose the page.
        may = (try? c.decodeIfPresent(BotMay.self, forKey: .may)) ?? nil
        memory = (try c.decodeIfPresent(Lossy<BotNote>.self, forKey: .memory))?.elements ?? []
    }
}

// MARK: Phone → Mac

nonisolated extension ClientMessage {
    /// The JSON of `bot_chat`, `bot_send`, `bot_seen` and `bot_page` (`json(id:)` hands them here).
    var botChatsJSON: [String: Any] {
        switch self {
        case .botChat(let bot, let conversation, let before, let limit):
            var o: [String: Any] = ["type": "bot_chat", "bot_id": bot]
            if let conversation { o["conversation"] = conversation }
            if let before { o["before"] = before }
            if let limit { o["limit"] = limit }
            return o
        case .botSend(let bot, let conversation, let text):
            var o: [String: Any] = ["type": "bot_send", "bot_id": bot, "text": text]
            if let conversation { o["conversation"] = conversation }
            return o
        case .botSeen(let bot, let conversation, let taken):
            var o: [String: Any] = ["type": "bot_seen", "bot_id": bot]
            if let conversation { o["conversation"] = conversation }
            if !taken.isEmpty { o["taken"] = taken }
            return o
        case .botPage(let bot):
            return ["type": "bot_page", "bot_id": bot]
        default:
            return [:]
        }
    }
}

// MARK: The list's order

nonisolated extension BotRow {
    /// One of Trek's own: it talks in a thread. Any other talks where it lives.
    var isTrekOwn: Bool { platform == "trek" }
}

nonisolated extension BotState {
    /// Only the user can move it on: an answer, its key again, a sign-in.
    var needsUser: Bool { self == .needsYou || self == .needsKey || self == .signedOut }
}

/// The bots as the list shows them: the computer sends them oldest first.
nonisolated struct BotsOrder: Hashable {
    /// Who stands at the top: the first the computer lists with `lead`, else the first of `sorted`.
    var lead: BotRow?
    /// Every bot: those that need the user, those at work, then the rest; each newest said first,
    /// and those that said nothing in the computer's order.
    var sorted: [BotRow]
    /// `sorted` without `lead`.
    var rest: [BotRow] { sorted.filter { $0.id != lead?.id } }

    init(_ bots: [BotRow]) {
        func rank(_ b: BotRow) -> Int { b.state.needsUser ? 0 : b.state == .working ? 1 : 2 }
        sorted = bots.enumerated().sorted { a, b in
            let (ra, rb) = (rank(a.element), rank(b.element))
            if ra != rb { return ra < rb }
            let (ta, tb) = (a.element.last?.at ?? .min, b.element.last?.at ?? .min)
            if ta != tb { return ta > tb }
            return a.offset < b.offset
        }.map(\.element)
        lead = bots.first(where: \.lead) ?? sorted.first
    }
}
