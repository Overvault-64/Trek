import SwiftUI

/// Whose chat a screen is: the bot is read from the list's feed, so its header changes as it
/// does (at work, needing you, paused).
struct BotSeat {
    let link: HostLink
    let feed: BotsFeed
    var botId: String
    /// Opens the bot's page.
    var page: () -> Void
    /// Makes another bot. Only where this chat is the whole Bots screen (there's one bot).
    var add: (() -> Void)? = nil

    var bot: BotRow? { feed.list?.bots.first { $0.id == botId } }
}

/// A bot's chat. One of Trek's own talks in a thread: this app's thread, under the bot's header.
/// A bot on another platform shows what was said where it lives (`BotTalk`). Before a bot of
/// Trek's own has been written to, its first words start its thread.
struct BotChatScreen: View {
    var link: HostLink
    let feed: BotsFeed
    var botId: String
    /// Makes another bot: this chat is the whole Bots screen.
    var add: (() -> Void)? = nil
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var showsPage = false
    /// The thread the first words here started, until the list names it too.
    @State private var started: String?

    private var bot: BotRow? { feed.list?.bots.first { $0.id == botId } }
    private var seat: BotSeat { BotSeat(link: link, feed: feed, botId: botId, page: { showsPage = true }, add: add) }
    /// `-TrekBotShows page` brought the page up, once.
    private static var shown = false

    var body: some View {
        content
            // The list isn't on screen under a chat: the chat keeps it asked for.
            .task { await feed.run(model) }
            .onAppear {
                if Launch.botShows == "page", !Self.shown {
                    Self.shown = true
                    showsPage = true
                }
            }
            .sheet(isPresented: $showsPage) {
                // Removed there: its chat goes too (where this chat is the whole screen, the
                // screen turns to what's left by itself).
                BotPageSheet(link: link, feed: feed, botId: botId, add: add) { dismiss() }
            }
    }

    @ViewBuilder
    private var content: some View {
        if let bot {
            if !bot.isTrekOwn {
                BotTalk(seat: seat, bot: bot, platform: feed.list?.platform(bot.platform),
                        feed: model.botChatFeed(botId, on: link), composer: model.botComposer(botId, on: link))
                    .id(botId)
            } else if let thread = started ?? bot.threadId.map({ link.qualified($0) }) {
                ThreadView(threadID: thread, bot: seat)
            } else {
                BotFirstWords(seat: seat, bot: bot, composer: model.botComposer(botId, on: link)) { started = $0 }
            }
        } else {
            BotMissing(link: link, asked: feed.list != nil) { feed.ask(model) }
        }
    }
}

/// Where a bot's chat would be while the list hasn't come, or once the bot isn't in it.
struct BotMissing: View {
    var link: HostLink
    /// The list came, without this bot.
    var asked: Bool
    var retry: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Group {
            if asked {
                ContentUnavailableView {
                    Label("This bot is gone", systemImage: "tray")
                } description: {
                    Text("\(link.name) doesn't have it any more. It was removed there.")
                } actions: {
                    Button("Back") { dismiss() }.buttonStyle(.content)
                }
            } else {
                MachineAsk(link: link, asking: "Asking \(link.name)…", ask: .bots, retry: retry)
                    .padding(.horizontal, 32)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Trek.background.ignoresSafeArea())
        .navigationBarTitleDisplayMode(.inline)
    }
}

// MARK: The bot's header

/// The bar of a bot's chat: the bot itself stands in the middle of it. A tap opens its page.
struct BotChatBar: ToolbarContent {
    var seat: BotSeat

    var body: some ToolbarContent {
        ToolbarItem(placement: .principal) {
            if let bot = seat.bot {
                Button(action: seat.page) {
                    BotCharacter(bot, link: seat.link, size: Self.size, spoken: false, lively: true)
                }
                .buttonStyle(.press)
                // It stands on its name, which is right under the bar.
                .frame(width: Self.size, height: 44, alignment: .bottom)
                .accessibilityLabel([bot.name, bot.words].filter { !$0.isEmpty }.joined(separator: ", "))
                .accessibilityHint("Opens its page")
            }
        }
        .sharedBackgroundVisibility(.hidden)
        if let add = seat.add {
            ToolbarItem(placement: .topBarTrailing) {
                Button(action: add) {
                    Label("New bot", systemImage: "plus").labelStyle(.titleAndIcon)
                }
            }
        }
    }

    static let size: CGFloat = 52
}

/// Under the bar: the bot's name on glass, and what's under it (who a chat is with). A tap opens
/// the bot's page.
struct BotNameplate<Under: View>: View {
    var seat: BotSeat
    var under: Under

    init(seat: BotSeat, @ViewBuilder under: () -> Under) {
        self.seat = seat
        self.under = under()
    }

    var body: some View {
        VStack(spacing: 4) {
            Button(action: seat.page) {
                HStack(spacing: 4) {
                    Text(seat.bot?.name ?? "Bot")
                        .font(.ui(.subheadline).weight(.semibold))
                        .foregroundStyle(Trek.foreground)
                        .lineLimit(1)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 9, weight: .bold))
                        .foregroundStyle(Trek.muted)
                        .accessibilityHidden(true)
                }
                .padding(.leading, 12)
                .padding(.trailing, 9)
                .frame(minHeight: 28)
                .glassEffect(.regular.interactive(), in: .capsule)
                .glassRim(Capsule())
                // A whole finger's worth around a small capsule.
                .padding(.vertical, 6)
                .padding(.horizontal, 16)
                .contentShape(Rectangle())
            }
            .buttonStyle(.press)
            .padding(.vertical, -6)
            .accessibilityLabel("\(seat.bot?.name ?? "This bot")'s page")
            under
        }
        .frame(maxWidth: .infinity)
    }
}

extension BotNameplate where Under == EmptyView {
    init(seat: BotSeat) {
        self.init(seat: seat) { EmptyView() }
    }
}

extension View {
    /// The header of a bot's chat, on a screen that isn't a thread: the bot in the bar, its name
    /// under it with `under`, and the computer's banner when it can't be reached.
    func botChatHeader(_ seat: BotSeat, @ViewBuilder under: () -> some View) -> some View {
        modifier(BotChatHeader(seat: seat, under: under()))
    }

    func botChatHeader(_ seat: BotSeat) -> some View {
        modifier(BotChatHeader(seat: seat, under: EmptyView()))
    }
}

private struct BotChatHeader<Under: View>: ViewModifier {
    var seat: BotSeat
    var under: Under
    @Environment(AppModel.self) private var model
    @Environment(\.horizontalSizeClass) private var sizeClass

    /// The computer, once it can't be reached (not while it's still connecting).
    private var unreachable: HostLink? {
        switch seat.link.connection {
        case .offline, .unauthorized, .identityChanged: seat.link
        case .idle, .connecting, .connected: nil
        }
    }

    func body(content: Content) -> some View {
        content
            .safeAreaBar(edge: .top, spacing: 0) {
                VStack(spacing: 6) {
                    if let link = unreachable {
                        ConnectionBanner(state: link.connection, detail: link.connectionText, host: link.name,
                                         retry: { model.retryNow(link) }, pairAgain: { model.pairAgain(link) },
                                         opensSettings: link.detailOpensSettings, notLetIn: link.notLetIn, floats: true)
                    }
                    BotNameplate(seat: seat) { under }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 6)
                .readableWidth(extra: 40)
            }
            .navigationTitle(seat.bot?.name ?? "Bot")
            .navigationBarTitleDisplayMode(.inline)
            .toolbarVisibility(sizeClass == .regular ? .automatic : .hidden, for: .tabBar)
            .toolbar { BotChatBar(seat: seat) }
    }
}

// MARK: Before the first words

/// One of Trek's own bots that hasn't been written to yet: it stands there, and what's sent
/// starts its thread. Words that don't go stay in the box, with why.
struct BotFirstWords: View {
    var seat: BotSeat
    var bot: BotRow
    let composer: ComposerState
    /// The thread the words started.
    var started: (String) -> Void
    @Environment(AppModel.self) private var model
    @State private var sending = false
    @State private var why: String?

    var body: some View {
        @Bindable var c = composer
        ScrollView {
            VStack(spacing: 10) {
                Text("Nothing said yet").font(.ui(.headline))
                Text(bot.detail?.isEmpty == false ? "\(bot.name): \(bot.detail ?? "")" : "Ask \(bot.name) for something, and its answer comes here.")
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                if let why {
                    Label(why, systemImage: "exclamationmark.circle")
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.failed)
                        .multilineTextAlignment(.center)
                        .padding(.top, 6)
                }
            }
            .padding(.horizontal, 32)
            .padding(.top, 90)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .background(Trek.background)
        .glassFoot {
            Composer(text: $c.draft, mode: .constant(.steer), photos: .constant([]), files: .constant([]),
                     placeholder: "Ask \(bot.name)", working: false, attaches: false, uploading: sending,
                     focusRequest: composer.focusRequest, echoDropped: composer.echoDropped, send: send, stop: {})
                .padding(.horizontal, 14)
                .padding(.bottom, 6)
                .padding(.top, 8)
                .readableWidth(extra: 40)
        }
        .botChatHeader(seat)
    }

    private func send() {
        let text = composer.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !sending else { return }
        (sending, why) = (true, nil)
        model.sendToBot(bot.id, name: bot.name, text: text, on: seat.link) { result in
            sending = false
            switch result {
            case .success(let thread):
                composer.cleared(after: text)
                seat.feed.ask(model, after: true)
                if let thread { started(thread) }
            case .failure(let no):
                // Nothing is known to have gone: the words are still in the box.
                why = no.message
            }
        }
    }
}
