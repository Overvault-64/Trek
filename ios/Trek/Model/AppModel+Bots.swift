import Foundation

// Bots as chats (BotChatsProtocol.swift): a page of a conversation, words to a bot, what was
// seen, and a bot's page. Asked only of a computer that serves `bot_chats`; any other hears so
// here and gets nothing sent.

/// Why something asked about a bot didn't come back: the words to show, and the code for what to
/// do next (`not_found`: ask without the conversation, or the bot is gone).
struct BotRefusal: Error, Hashable {
    var code: ErrorCode
    var message: String
}

extension AppModel {
    /// The newest page of a bot's conversation on another platform, or the page before `before`.
    /// `conversation` none: its standing one, else its newest.
    func botChat(_ botId: String, conversation: String? = nil, before: String? = nil, limit: Int? = nil, on link: HostLink,
                 done: @escaping (Result<BotChat, BotRefusal>) -> Void) {
        if let no = withoutBotChats(link) { return done(.failure(no)) }
        request(.botChat(botId: botId, conversation: conversation, before: before, limit: limit), on: link) { reply in
            switch reply {
            case .botChat(_, let chat): done(.success(chat))
            case .error(_, let code, let text): done(.failure(BotRefusal(code: code, message: text)))
            default: done(.failure(BotRefusal(code: .unreadable, message: "\(link.name) didn't answer.")))
            }
        }
    }

    /// Words to a bot. `done` gets the thread they went to for one of Trek's own (this app's id
    /// for it: its chat from now on), nil for a bot elsewhere, or why nothing is known to have
    /// gone: the words stay in the box. One of Trek's own with a thread takes `send` instead.
    func sendToBot(_ botId: String, name: String, conversation: String? = nil, text: String, on link: HostLink,
                   done: @escaping (Result<String?, BotRefusal>) -> Void) {
        if let no = withoutBotChats(link) { return done(.failure(no)) }
        // Asked by the bot's name before anything goes; `request` holds every other way in.
        let recipient = SharingRecipient(agent: name.isEmpty ? nil : name)
        guard mayShare(with: recipient, on: link,
                       then: { [weak self] in
                           self?.sendToBot(botId, name: name, conversation: conversation, text: text, on: link, done: done)
                       },
                       declined: { done(.failure(BotRefusal(code: .notSent, message: SharingConsent.notSent))) }) else { return }
        request(.botSend(botId: botId, conversation: conversation, text: text), on: link) { reply in
            switch reply {
            case .ack(_, let tid, _, _): done(.success(tid.map { link.qualified($0) }))
            case .error(_, let code, let text): done(.failure(BotRefusal(code: code, message: text)))
            default: done(.failure(BotRefusal(code: .unreadable, message: "\(link.name) didn't answer.")))
            }
        }
    }

    /// Its chat is open and in front. `taken`: the unsent entries dealt with here, which the
    /// computer keeps until a phone names them.
    func botSeen(_ botId: String, conversation: String? = nil, taken: [String] = [], on link: HostLink) {
        guard link.botChats else { return }
        request(.botSeen(botId: botId, conversation: conversation, taken: taken), on: link)
    }

    func botPage(_ botId: String, on link: HostLink, done: @escaping (Result<BotPage, BotRefusal>) -> Void) {
        if let no = withoutBotChats(link) { return done(.failure(no)) }
        request(.botPage(botId: botId), on: link) { reply in
            switch reply {
            case .botPage(_, let page): done(.success(page))
            case .error(_, let code, let text): done(.failure(BotRefusal(code: code, message: text)))
            default: done(.failure(BotRefusal(code: .unreadable, message: "\(link.name) didn't answer.")))
            }
        }
    }

    /// The chat with a bot on another platform, kept while the app runs: leaving its screen
    /// loses nothing that's on its way or didn't go.
    func botChatFeed(_ botId: String, on link: HostLink) -> BotChatFeed {
        let key = Self.botKey(botId, on: link)
        if let feed = botChatFeeds[key] { return feed }
        let feed = BotChatFeed(link: link, botId: botId)
        botChatFeeds[key] = feed
        return feed
    }

    /// What's being written to a bot that has no thread: kept like a thread's draft.
    func botComposer(_ botId: String, on link: HostLink) -> ComposerState {
        composer(Self.botKey(botId, on: link))
    }

    private static func botKey(_ botId: String, on link: HostLink) -> String { "bot \(link.id) \(botId)" }

    /// What a computer from before `bot_chats` is told instead of being asked.
    private func withoutBotChats(_ link: HostLink) -> BotRefusal? {
        link.botChats ? nil : BotRefusal(code: .notSent, message: link.needsUpdateLine(for: "Bots"))
    }
}
