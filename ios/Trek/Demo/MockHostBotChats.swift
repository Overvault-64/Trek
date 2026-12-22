import Foundation

/// The demo Mac's bots as chats: a conversation with each bot that lives elsewhere, words to one
/// (it answers a moment later), what was seen, and each bot's page, as a real Mac gives them.
/// One of its own bots talks in a thread, started with its first message.
extension MockHost {
    func takeBotChats(_ message: ClientMessage, id: String?) {
        typealias D = DemoIntegrations
        typealias C = DemoBotChats
        func bot(_ botId: String) -> BotRow? {
            if let row = D.bots.first(where: { $0.id == botId }) { return row }
            deliver(.error(re: id, code: .notFound, message: "That bot isn't here any more"))
            return nil
        }
        switch message {
        case .botChat(let botId, let conversation, let before, let limit):
            guard let row = bot(botId) else { return }
            guard row.platform != "trek" else {
                return deliver(.error(re: id, code: .badRequest, message: "\(row.name) talks in its thread"))
            }
            let key = C.conversation(of: row)
            guard conversation == nil || conversation == key?.id else {
                return deliver(.error(re: id, code: .notFound, message: "That chat isn't open on this Mac any more"))
            }
            var all = C.messages[botId] ?? []
            if let before, let i = all.firstIndex(where: { $0.id == before }) { all = Array(all[..<i]) }
            let page = Array(all.suffix(min(limit ?? 50, 100)))
            deliver(.botChat(re: id, BotChat(botId: botId, conversation: key?.id, messages: page, more: page.count < all.count,
                                             working: C.working.contains(botId),
                                             cantSend: row.on ? nil : "This bot is paused: resume it to send.")), after: 0.25)
        case .botSend(let botId, let conversation, let text):
            guard let row = bot(botId) else { return }
            if row.platform == "trek" {
                // Its chat is a thread: this one's, or a new one that it keeps.
                if let tid = row.threadId {
                    send(.send(threadId: tid, text: text, mode: nil, images: []), id: id)
                } else {
                    send(.newThread(projectId: "", agent: agents[0].key, model: nil, text: text, worktree: false, effort: nil,
                                    access: nil, plan: false, images: []), id: id)
                    D.setBot(botId) { $0.threadId = newestThread }
                }
                return
            }
            guard row.on else {
                return deliver(.error(re: id, code: .conflict, message: "This bot is paused: resume it to send."))
            }
            let key = C.conversation(of: row)
            guard conversation == key?.id || (conversation == nil && row.platform != "telegram") else {
                let code: ErrorCode = conversation == nil ? .badRequest : .notFound
                return deliver(.error(re: id, code: code, message: conversation == nil ? "Say which chat it goes to" : "That chat isn't open on this Mac any more"))
            }
            let now = RemoteCard.nowMs()
            C.add(BotMessage(id: "\(now)-0", from: .you, text: text, at: now), to: botId, mine: true)
            C.working.insert(botId)
            deliver(.ack(re: id, threadId: nil), after: 0.2)
            later(2.5) {
                let at = RemoteCard.nowMs()
                C.working.remove(botId)
                C.add(BotMessage(id: "\(at)-0", from: .bot, text: "Noted. I'll have it for you shortly.", at: at), to: botId, mine: false)
            }
        case .botSeen(let botId, _, _):
            D.setBot(botId) { $0.unread = 0 }
            deliver(.ack(re: id, threadId: nil))
        case .botPage(let botId):
            guard let row = bot(botId) else { return }
            deliver(.botPage(re: id, C.page(of: row)), after: 0.25)
        default:
            break
        }
    }
}

/// What the demo Mac's bots have said, and what each one's page holds.
enum DemoBotChats {
    /// The bots with a message on its way.
    static var working: Set<String> = []

    static var messages: [String: [BotMessage]] = {
        let now = RemoteCard.nowMs()
        func at(_ minutes: Int64) -> Int64 { now - minutes * 60_000 }
        return [
            "bot-tg": [
                BotMessage(id: "\(at(190))-0", from: .person, name: "Ana", text: "Morning! Did the quote go out?", at: at(190)),
                BotMessage(id: "\(at(188))-0", from: .bot, text: "It went out at 9:02, with the two changes from Friday.", at: at(188),
                           files: ["quote.pdf"]),
                BotMessage(id: "\(at(187))-0", from: .you, text: "Thanks. I'll call them after lunch.", at: at(187)),
                BotMessage(id: "\(at(6))-0", from: .person, name: "Ana", text: "Is the invoice out yet?", at: at(6)),
            ],
            "bot-routine": [
                BotMessage(id: "\(at(120))-0", from: .bot, text: "Three things today. **This is plain text**, including <script> and https://example.com.",
                           at: at(120)),
            ],
        ]
    }()

    /// The one conversation a chat app's bot has here; a bot elsewhere has only its standing one.
    static func conversation(of bot: BotRow) -> BotConversation? {
        bot.platform == "telegram" ? BotConversation(id: "demo-chat-ana", title: "Ana", at: messages[bot.id]?.last?.at ?? 0, waits: bot.state == .needsYou) : nil
    }

    static func add(_ message: BotMessage, to botId: String, mine: Bool) {
        messages[botId, default: []].append(message)
        DemoIntegrations.setBot(botId) { row in
            row.last = BotLast(text: message.text, at: message.at, mine: mine ? true : nil)
            if !mine { row.unread += 1 }
            if row.state == .needsYou, mine { (row.state, row.words, row.doing, row.since) = (.connected, "Connected", nil, nil) }
        }
    }

    static func page(of bot: BotRow) -> BotPage {
        let now = RemoteCard.nowMs()
        guard bot.platform == "trek" else {
            return BotPage(botId: bot.id, did: [BotDid(at: now - 6 * 60_000, text: "A message came in"),
                                                 BotDid(at: now - 188 * 60_000, text: "Answered in a chat")])
        }
        return BotPage(
            botId: bot.id, instructions: bot.detail.map { "\($0)." } ?? "",
            threads: bot.threadId.map { [BotThread(threadId: $0, title: "Chat with \(bot.name)", at: now)] } ?? [],
            did: [BotDid(at: now - 10 * 3_600_000, text: "Ran its routine"),
                  BotDid(at: now - 34 * 3_600_000, text: "It took too long to answer", failed: true)],
            schedule: bot.schedule, nextRun: bot.nextRun, lastRun: now - 10 * 3_600_000,
            routine: bot.schedule == nil ? "" : "List what needs me today, most urgent first.",
            may: BotMay(level: "Supervised", words: "Asks before every edit and command.", uses: ["GitHub"], starts: nil),
            memory: [BotNote(text: "Prefers short lists", at: now - 3 * 86_400_000, pinned: true),
                     BotNote(text: "Mondays start with the planning thread", at: now - 86_400_000)])
    }
}
