import AuthenticationServices
import SwiftUI

/// Settings › This iPhone › ChatGPT: the user's ChatGPT plan in Trek (OpenAI's UI guidelines for
/// plan usage: what the button says, the first-time card, where usage is managed). Sign in, see
/// which account is in use, switch, sign out. Free in Trek.
struct ChatGPTView: View {
    @Environment(\.webAuthenticationSession) private var web
    private var accounts: ChatGPTAccounts { .shared }

    /// Accounts with a session, then those kept to sign in to again.
    private var signedIn: [ChatGPTAccount] { accounts.all.filter(\.signedIn) }
    private var signedOut: [ChatGPTAccount] { accounts.all.filter { !$0.signedIn } }
    /// With nobody signed in, Continue with ChatGPT is the last one's way back.
    private var others: [ChatGPTAccount] { signedIn.isEmpty ? signedOut.filter { $0.id != accounts.last?.id } : signedOut }

    var body: some View {
        List {
            ChatGPTSection()

            if !signedIn.isEmpty {
                Section {
                    ForEach(signedIn) { row($0) }
                } header: {
                    Text(signedIn.count > 1 ? "Accounts" : "Account")
                }

                Section {
                    if accounts.active != nil { ChatGPTPlanRow() }
                    if accounts.readingModels {
                        HStack {
                            Text("Reading its models…").foregroundStyle(Trek.muted)
                            Spacer()
                            ProgressView()
                        }
                    } else if let a = accounts.active {
                        let n = PhoneModelLists.cached(ChatGPTAccounts.list(a.id)).count
                        Button(n > 0 ? "\(n) model\(n == 1 ? "" : "s") · Check again" : "Read its models") {
                            accounts.note = nil
                            Task { await accounts.readModels(a) }
                        }
                    }
                }
            }

            if !accounts.all.isEmpty {
                Section {
                    ForEach(others) { a in
                        Button("Sign in to \(accounts.label(a))") { signIn(a) }
                            .swipeActions { Button("Forget", role: .destructive) { accounts.forget(a) } }
                            .contextMenu { Button("Forget This Account", systemImage: "trash", role: .destructive) { accounts.forget(a) } }
                    }
                    Button("Use a different account") { signIn(nil) }
                        .accessibilityIdentifier("chatgpt-another")
                    if signedIn.isEmpty, let last = accounts.last {
                        Button("Forget \(accounts.label(last))", role: .destructive) { accounts.forget(last) }
                            .accessibilityIdentifier("chatgpt-forget")
                    }
                }
                .disabled(accounts.signingIn)
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle("ChatGPT")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { accounts.reload() }
        .onDisappear { accounts.note = nil }
        .welcomesToChatGPT()
    }

    private func signIn(_ a: ChatGPTAccount?, consent: Bool = false) {
        let web = web
        Task { await accounts.signIn(a, consent: consent, web: web) }
    }

    @ViewBuilder private func row(_ a: ChatGPTAccount) -> some View {
        let inUse = a.id == accounts.active?.id
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(accounts.label(a)).font(.ui(.headline)).lineLimit(2)
                    Text(!a.usesPlan ? "Signed in. Plan use is off." : inUse ? "In use" : "Ready")
                        .font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                }
                Spacer(minLength: 6)
                if inUse {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(Trek.done).accessibilityHidden(true)
                }
            }
            .accessibilityElement(children: .combine)
            if !a.usesPlan {
                Text("To run threads on it, let Trek use your ChatGPT plan.")
                    .font(.ui(.footnote)).foregroundStyle(Trek.muted)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.vertical, 2)
        if !a.usesPlan {
            Button("Turn on plan use") { signIn(a, consent: true) }.disabled(accounts.signingIn)
        } else if !inUse {
            Button("Use this account") { accounts.use(a) }
        }
        Button(role: .destructive) {
            Task { await accounts.signOut(a) }
        } label: {
            HStack {
                Text(signedIn.count > 1 ? "Sign out of \(accounts.label(a))" : "Sign out")
                if accounts.leaving.contains(a.id) { Spacer(); ProgressView() }
            }
        }
        .disabled(accounts.leaving.contains(a.id))
        .accessibilityIdentifier("chatgpt-sign-out")
    }
}

/// What the plan does in Trek, and the button that signs in to it while nothing is: first in
/// Settings › This iPhone, and on ChatGPT's own page.
struct ChatGPTSection: View {
    @Environment(\.webAuthenticationSession) private var web
    private var accounts: ChatGPTAccounts { .shared }

    var body: some View {
        let signedIn = accounts.all.contains(where: \.signedIn)
        let last = accounts.last
        Section {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 12) {
                    AgentGlyph(key: "openai", size: 30)
                    Text("Use your ChatGPT plan").font(.ui(.title3).weight(.semibold))
                }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isHeader)
                Text("Run threads on this \(ThisDevice.noun) with the usage included in your ChatGPT plan or credits. There's no key to copy.")
                    .font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                    .fixedSize(horizontal: false, vertical: true)
                if !signedIn {
                    ContinueWithChatGPT(busy: accounts.signingIn) {
                        let web = web
                        Task { await accounts.signIn(last, web: web) }
                    }
                    if let last {
                        Text("Signs in to \(accounts.label(last)) again.")
                            .font(.ui(.footnote)).foregroundStyle(Trek.muted)
                    }
                }
                if let note = accounts.note {
                    Label(note, systemImage: "exclamationmark.triangle.fill")
                        .font(.ui(.footnote)).foregroundStyle(Trek.failed)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("chatgpt-note")
                }
            }
            .padding(.vertical, 6)
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        } footer: {
            Text("Free in Trek, with or without Trek Plus. Your sign-in stays in this \(ThisDevice.noun)'s Keychain.")
                .font(.ui(.footnote))
        }
    }
}

/// OpenAI's button for starting the sign-in: its words, its mark, black on light and white on
/// dark, at the proportions of its brand sheet (45 high, a 21-point mark, 12-point corners).
struct ContinueWithChatGPT: View {
    var busy = false
    var action: () -> Void
    @Environment(\.colorScheme) private var scheme
    @ScaledMetric(relativeTo: .body) private var mark: CGFloat = 21

    private var ink: Color { scheme == .dark ? .black : .white }

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                if busy {
                    ProgressView().tint(ink).frame(width: mark, height: mark)
                } else {
                    Image("glyph-openai").renderingMode(.template).resizable().scaledToFit().frame(width: mark, height: mark)
                }
                Text("Continue with ChatGPT").font(.ui(.body).weight(.semibold))
            }
            .foregroundStyle(ink)
            .padding(.horizontal, 18)
            .padding(.vertical, 11)
            .frame(maxWidth: 340, minHeight: 45)
            .background(scheme == .dark ? Color.white : .black, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(busy)
        .accessibilityIdentifier("continue-with-chatgpt")
    }
}

/// "Using ChatGPT plan", with where its usage is managed: beside the model menu and the composer
/// of a thread that runs on it. At the limit it says so, and Manage usage is what to do.
struct ChatGPTPlanRow: View {
    /// Over the composer: smaller, on its own plate only at the limit.
    var compact = false
    private var limited: Bool { ChatGPTAccounts.shared.limited }

    var body: some View {
        BesideOrOver(spacing: 8) {
            HStack(spacing: 7) {
                Image("glyph-openai").renderingMode(.template).resizable().scaledToFit()
                    .frame(width: 15, height: 15).accessibilityHidden(true)
                Text(limited ? "Usage limit reached" : "Using ChatGPT plan")
                    .fontWeight(limited ? .semibold : .medium)
            }
            if !compact || limited { Spacer(minLength: 4) }
            Link("Manage usage", destination: ChatGPTEndpoints.usage)
                .fontWeight(.semibold)
                .foregroundStyle(limited ? Trek.background : Trek.accent)
                .padding(.horizontal, limited ? 12 : 0)
                .padding(.vertical, limited ? 6 : 0)
                .background { if limited { Capsule().fill(Trek.foreground) } }
        }
        .font(.ui(compact ? .footnote : .subheadline))
        .foregroundStyle(limited ? Trek.foreground : Trek.muted)
        .padding(compact && limited ? 10 : 0)
        .background { if compact && limited { RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Trek.foreground.opacity(0.06)) } }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chatgpt-plan")
    }
}

/// Once, after the first sign-in with plan use on.
private struct ChatGPTWelcome: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                AgentGlyph(key: "openai", size: 56).padding(.top, 28)
                Text("You're using your ChatGPT plan")
                    .font(.ui(.title2).weight(.semibold)).multilineTextAlignment(.center)
                    .accessibilityAddTraits(.isHeader)
                Text("ChatGPT threads on this \(ThisDevice.noun) use the usage included in your plan or credits. You can see it, and give Trek a limit, in ChatGPT's settings.")
                    .font(.ui(.body)).foregroundStyle(Trek.muted).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                Button { dismiss() } label: {
                    Text("Got it").font(.ui(.body).weight(.semibold)).frame(maxWidth: .infinity).padding(.vertical, 6)
                }
                .buttonStyle(.borderedProminent)
                .tint(Trek.foreground)
                .foregroundStyle(Trek.background)
                .padding(.top, 8)
                .accessibilityIdentifier("chatgpt-got-it")
                Link("Manage usage", destination: ChatGPTEndpoints.usage).font(.ui(.subheadline))
            }
            .padding(24)
            .frame(maxWidth: 480)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .presentationDetents([.medium, .large])
    }
}

extension View {
    /// Shows the welcome once, over this page while it's the one on top.
    func welcomesToChatGPT() -> some View { modifier(WelcomesToChatGPT()) }
}

private struct WelcomesToChatGPT: ViewModifier {
    /// A page under another in the same stack leaves it to that one.
    @State private var onTop = false
    private var accounts: ChatGPTAccounts { .shared }

    func body(content: Content) -> some View {
        content
            .onAppear { onTop = true }
            .onDisappear { onTop = false }
            .sheet(isPresented: Binding(get: { onTop && accounts.welcoming }, set: { if !$0 { accounts.welcoming = false } })) {
                ChatGPTWelcome()
            }
    }
}
