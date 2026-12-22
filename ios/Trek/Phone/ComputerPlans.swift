import SwiftUI

/// A subscription whose maker lets it run in its own app alone: that app runs on a paired computer,
/// signed in with the maker's own sign-in, and its threads are started and followed from here.
struct ComputerPlan: Identifiable, Equatable {
    var id: String
    var name: String
    /// Which subscriptions it takes.
    var plans: String
    /// The keys of its agent on a computer, the usual one first.
    var agents: [String]

    static let all = [
        ComputerPlan(id: "claude-code", name: "Claude", plans: "Pro, Max or Team", agents: ["claude-code"]),
        ComputerPlan(id: "gemini", name: "Gemini", plans: "Google AI plans, in Antigravity", agents: ["acp:antigravity", "acp:antigravity-acp"]),
        ComputerPlan(id: "grok", name: "Grok", plans: "SuperGrok or X Premium", agents: ["acp:grok"]),
        ComputerPlan(id: "github-copilot", name: "GitHub Copilot", plans: "Any Copilot plan", agents: ["acp:github-copilot"]),
        ComputerPlan(id: "cursor", name: "Cursor", plans: "Any Cursor plan", agents: ["acp:cursor"]),
    ]

    /// Its agent on `link`, signed in.
    func agent(on link: HostLink) -> AgentOption? {
        agents.lazy.compactMap { key in link.agents.first { $0.key == key } }.first
    }
}

/// Settings › This iPhone › Add a subscription: every one that can be used here, on this phone by
/// itself or on the user's computer.
struct SubscriptionsView: View {
    @Environment(AppModel.self) private var model
    private var book: PhoneAccountBook { .shared }
    private var chatGPT: ChatGPTAccounts { .shared }
    @State private var scanning = false
    @State private var starting: Start?
    /// By plan: the computer its sign-in was opened on, or why it wasn't.
    @State private var opened: [String: String] = [:]
    @State private var asking: String?
    @State private var refused: [String: String] = [:]

    private struct Start: Identifiable {
        var link: HostLink
        var agent: String
        var id: String { "\(link.id) \(agent)" }
    }

    private var computers: [HostLink] { model.links.filter { !$0.isPhone } }

    var body: some View {
        List {
            // What works at once comes first.
            if computers.isEmpty {
                onPhone
                onComputer
            } else {
                onComputer
                onPhone
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle("Add a subscription")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear {
            book.reload()
            chatGPT.reload()
        }
        .sheet(isPresented: $scanning) {
            ScannerSheet { link in
                scanning = false
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { model.offer(link) }
            }
        }
        .sheet(item: $starting) { s in
            NewThreadSheet(on: s.link, agent: s.agent) { model.openRequest = $0 }
        }
    }

    private var onPhone: some View {
        Section {
            NavigationLink {
                ChatGPTView()
            } label: {
                ModelSourceRow(key: PhoneAgents.chatGPT, name: "ChatGPT", words: "Your ChatGPT plan or credits", ready: chatGPT.active.map { !book.out.contains(PhoneAgents.chatGPT($0.id)) } ?? false)
            }
            .accessibilityIdentifier("chatgpt")
            ForEach(PhoneCatalog.subscriptions) { p in
                NavigationLink {
                    ServiceView(provider: p)
                } label: {
                    ModelSourceRow(key: p.id, name: p.name, words: p.blurb, ready: book.ready(p))
                        .marksPlus(!model.allows(.deviceModels))
                }
                .accessibilityIdentifier("provider-\(p.id)")
            }
        } header: {
            Text("On this \(ThisDevice.noun)")
        } footer: {
            Text("These run right here, with no computer. Messages go from this \(ThisDevice.noun) straight to the service.")
                .font(.ui(.footnote))
        }
    }

    // MARK: On a computer

    private var onComputer: some View {
        Section {
            ForEach(ComputerPlan.all) { plan in row(plan) }
        } header: {
            Text(only.map { "On \($0.name)" } ?? "On your computer")
        } footer: {
            Text(computerNote).font(.ui(.footnote))
        }
    }

    /// The one computer paired, where it's one: the section is named for it, not every row.
    private var only: HostLink? { computers.count == 1 ? computers[0] : nil }

    private var computerNote: String {
        if let only, only.connection != .connected { return "\(only.name) isn't connected." }
        if let only, !only.serves(.agentSignIn) { return "To add one, sign in on \(only.name), in Trek's Settings › Agents & Subscriptions." }
        return "Trek runs each one's own app on your computer, on your plan. Start its threads and answer it from here."
    }

    private func row(_ plan: ComputerPlan) -> some View {
        let ready = computers.first { $0.connection == .connected && plan.agent(on: $0) != nil }
        let there = ready ?? computers.first { $0.connection == .connected } ?? computers.first
        return Button {
            tap(plan, ready: ready, there: there)
        } label: {
            HStack(spacing: 14) {
                AgentGlyph(key: plan.id, size: 30)
                BesideOrOver(spacing: 8) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(plan.name).font(.ui(.headline)).foregroundStyle(Trek.foreground)
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            if ready != nil {
                                Image(systemName: "checkmark.circle.fill").font(.ui(.footnote)).foregroundStyle(Trek.done).accessibilityHidden(true)
                            }
                            Text(words(plan, ready: ready, there: there)).foregroundStyle(Trek.muted)
                        }
                        .font(.ui(.subheadline))
                        if let why = refused[plan.id], ready == nil {
                            Text(why).font(.ui(.footnote)).foregroundStyle(Trek.failed)
                        }
                    }
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    if asking == plan.id {
                        ProgressView()
                    } else if let verb = verb(plan, ready: ready, there: there) {
                        Text(verb).font(.ui(.subheadline).weight(.semibold)).foregroundStyle(Trek.link)
                    }
                }
            }
            .padding(.vertical, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(asking != nil || (ready == nil && there != nil && there?.connection != .connected))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("computer-plan-\(plan.id)")
    }

    private func words(_ plan: ComputerPlan, ready: HostLink?, there: HostLink?) -> String {
        if let ready { return only == nil ? "Ready on \(ready.name)" : "Ready" }
        guard let there else { return plan.plans }
        if only != nil { return opened[plan.id] == there.id ? "Finish signing in there" : plan.plans }
        if there.connection != .connected { return "\(plan.plans) · \(there.name) isn't connected" }
        if opened[plan.id] == there.id { return "Finish signing in on \(there.name)" }
        return there.serves(.agentSignIn) ? "\(plan.plans) · on \(there.name)" : "Sign in on \(there.name), in Trek's Settings › Agents & Subscriptions"
    }

    private func verb(_ plan: ComputerPlan, ready: HostLink?, there: HostLink?) -> String? {
        if ready != nil { return "New thread" }
        guard let there else { return "Pair" }
        guard there.connection == .connected, there.serves(.agentSignIn) else { return nil }
        return opened[plan.id] == there.id ? "Open again" : "Sign in"
    }

    private func tap(_ plan: ComputerPlan, ready: HostLink?, there: HostLink?) {
        if let ready, let agent = plan.agent(on: ready) {
            starting = Start(link: ready, agent: agent.key)
            return
        }
        guard let there else {
            // Its computer is the first: one is free.
            if model.mayPair(hostId: nil) { scanning = true } else { model.askForPlus(.moreComputers) }
            return
        }
        guard there.connection == .connected, there.serves(.agentSignIn) else { return }
        asking = plan.id
        refused[plan.id] = nil
        model.request(.agentSignIn(agent: plan.agents[0]), on: there) { reply in
            asking = nil
            switch reply {
            case .ack: opened[plan.id] = there.id
            case .error(_, _, let why): refused[plan.id] = why
            default: break
            }
        }
    }
}
