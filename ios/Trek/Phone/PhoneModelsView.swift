import AuthenticationServices
import SwiftUI
#if canImport(FoundationModels)
import FoundationModels
#endif

/// Settings › This iPhone: the models threads on this phone can use, simplest first. The user's
/// ChatGPT plan, then what runs on the phone itself (Apple's model, and ones from Hugging Face),
/// then the services they've set up with a key or a server of their own.
struct PhoneModelsView: View {
    @Environment(AppModel.self) private var model
    @State private var keys: Set<String> = Set(PhoneCatalog.providers.map(\.id).filter(PhoneKeys.has))
    @State private var servers = CustomServers.all()
    private var store: LocalModelStore { .shared }
    private var chatGPT: ChatGPTAccounts { .shared }

    private var ready: [PhoneProviderInfo] { PhoneCatalog.providers.filter { keys.contains($0.id) } }

    var body: some View {
        List {
            if chatGPT.all.isEmpty {
                ChatGPTSection()
            } else {
                Section {
                    NavigationLink {
                        ChatGPTView()
                    } label: {
                        ModelSourceRow(key: PhoneAgents.chatGPT, name: "ChatGPT", words: chatGPTWords, ready: chatGPT.active != nil)
                    }
                    .accessibilityIdentifier("chatgpt")
                } header: {
                    Text("Your subscription")
                } footer: {
                    Text(PlusFeature.chatGPTSplit).font(.ui(.footnote))
                }
            }

            Section {
                if let onDevice = OnDeviceStatus.current {
                    let row = ModelSourceRow(key: PhoneAgents.onDevice, name: "Apple Intelligence", words: onDevice.words, ready: onDevice == .ready)
                    if model.allows(.newThreads) {
                        row
                    } else {
                        // It has no page of its own to say it on: starting a thread with it is Plus.
                        Button { model.askForPlus(.newThreads) } label: { row.marksPlus(true).contentShape(Rectangle()) }
                            .buttonStyle(.plain)
                            .accessibilityIdentifier("on-device")
                    }
                    if onDevice == .turnedOff, let url = URL(string: UIApplication.openSettingsURLString) {
                        Link("Open Settings", destination: url)
                    }
                }
                NavigationLink {
                    LocalModelsView()
                } label: {
                    ModelSourceRow(key: PhoneAgents.local, name: "Models from Hugging Face", words: localWords,
                                   ready: LocalModels.all.contains { store.state($0) == .ready })
                        .marksPlus(locked)
                }
                .accessibilityIdentifier("local-models")
            } header: {
                Text("On this \(ThisDevice.noun)")
            } footer: {
                Text("They work offline, and the conversation stays on this \(ThisDevice.noun).")
                    .font(.ui(.footnote))
            }

            Section {
                ForEach(ready) { p in
                    NavigationLink {
                        ProviderKeyView(provider: p, saved: true)
                    } label: {
                        ModelSourceRow(key: p.id, name: p.name, words: savedWords(p), ready: true)
                            .marksPlus(locked)
                    }
                    .accessibilityIdentifier("provider-\(p.id)")
                }
                ForEach(servers) { s in
                    NavigationLink {
                        CustomServerView(server: s)
                    } label: {
                        ModelSourceRow(key: s.logo ?? s.agentKey, name: s.name, words: serverWords(s), ready: !s.models.isEmpty)
                            .marksPlus(locked)
                    }
                    .accessibilityIdentifier("server-\(s.name)")
                }
                if ready.count < PhoneCatalog.providers.count {
                    NavigationLink {
                        ProvidersView()
                    } label: {
                        AddRow(symbol: "key", name: "Add a provider", words: "Claude, GPT, Gemini and more, with an API key")
                            .marksPlus(locked)
                    }
                    .accessibilityIdentifier("add-provider")
                }
                NavigationLink {
                    CustomServerView(server: nil)
                } label: {
                    AddRow(symbol: "server.rack", name: "Add your own server", words: "Ollama, LM Studio, llama.cpp or a company address")
                        .marksPlus(locked)
                }
                .accessibilityIdentifier("add-server")
            } header: {
                Text("Other services")
            } footer: {
                Text("Messages go from this \(ThisDevice.noun) straight to the service you pick, never through Trek. A provider bills your own account with it.")
                    .font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle(ThisDevice.name)
        .onReceive(NotificationCenter.default.publisher(for: PhoneKeys.changed)) { _ in read() }
        .onAppear {
            store.refresh()
            chatGPT.reload()
            read()
        }
        .welcomesToChatGPT()
    }

    private func read() {
        keys = Set(PhoneCatalog.providers.map(\.id).filter(PhoneKeys.has))
        servers = CustomServers.all()
    }

    /// Without Plus: everything is shown, and what comes with it is marked.
    private var locked: Bool { !model.allows(.deviceModels) }

    private var chatGPTWords: String {
        guard let a = chatGPT.active else {
            if chatGPT.all.contains(where: \.ready) { return "Choose the account to use" }
            return chatGPT.all.contains(where: \.signedIn) ? "Plan use is off" : "Sign in again to use your plan"
        }
        return chatGPT.limited ? "Usage limit reached" : "Using your plan · \(chatGPT.label(a))"
    }

    private var localWords: String {
        let ready = LocalModels.all.filter { store.state($0) == .ready }
        if let busy = LocalModels.all.first(where: { store.state($0).isActive }) { return "Downloading \(busy.name)…" }
        if ready.isEmpty { return "Download one and it runs here, offline" }
        return "\(ready.count) downloaded · \(LocalModels.size(store.totalSize))"
    }

    private func savedWords(_ p: PhoneProviderInfo) -> String {
        let n = PhoneModelLists.models(for: p).count
        let synced = PhoneKeys.isSynced(p.id) ? " · iCloud Keychain" : ""
        return (n > 0 ? "\(n) model\(n == 1 ? "" : "s")" : "Key saved") + synced
    }

    private func serverWords(_ s: CustomServer) -> String {
        let n = s.models.count
        return n > 0 ? "\(n) model\(n == 1 ? "" : "s") · \(s.place)" : "No models yet · \(s.place)"
    }
}

/// A place models come from: its logo, name, how it stands, and a tick when it's ready.
private struct ModelSourceRow: View {
    var key: String
    var name: String
    var words: String
    var ready = false

    var body: some View {
        HStack(spacing: 14) {
            AgentGlyph(key: key, size: 30)
            VStack(alignment: .leading, spacing: 3) {
                Text(name).font(.ui(.headline))
                Text(words).font(.ui(.subheadline)).foregroundStyle(Trek.muted).lineLimit(3)
            }
            Spacer(minLength: 4)
            if ready {
                Image(systemName: "checkmark.circle.fill").foregroundStyle(Trek.done)
                    .accessibilityLabel("Ready")
                    .accessibilityHidden(words == "Ready")
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}

private struct AddRow: View {
    var symbol: String
    var name: String
    var words: String

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: symbol).font(.system(size: 18, weight: .regular)).foregroundStyle(Trek.muted)
                .frame(width: 30, height: 30).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(name).font(.ui(.headline))
                Text(words).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}

/// Settings › This iPhone › Add a provider: the ones not set up yet, and what each is for.
struct ProvidersView: View {
    @State private var keys: Set<String> = Set(PhoneCatalog.providers.map(\.id).filter(PhoneKeys.has))

    var body: some View {
        List {
            Section {
                ForEach(PhoneCatalog.providers) { p in
                    NavigationLink {
                        ProviderKeyView(provider: p, saved: keys.contains(p.id))
                    } label: {
                        ModelSourceRow(key: p.id, name: p.name, words: keys.contains(p.id) ? "Set up" : p.blurb, ready: keys.contains(p.id))
                    }
                    .accessibilityIdentifier("provider-\(p.id)")
                }
            } footer: {
                Text("An API key is a long code you make on the provider's site and paste here. What you use is billed to your account there. OpenRouter and Hugging Face also let you sign in, with no key to copy.")
                    .font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle("Add a provider")
        .navigationBarTitleDisplayMode(.inline)
        .onReceive(NotificationCenter.default.publisher(for: PhoneKeys.changed)) { _ in read() }
        .onAppear(perform: read)
    }

    private func read() { keys = Set(PhoneCatalog.providers.map(\.id).filter(PhoneKeys.has)) }
}

/// One provider's key: paste it (or sign in, for OpenRouter and Hugging Face), choose whether it syncs with
/// iCloud Keychain, see that it works, remove it.
struct ProviderKeyView: View {
    var provider: PhoneProviderInfo
    @State var saved: Bool
    @State private var key = ""
    @State private var sync = false
    @State private var synced = false
    @State private var check: PhoneKeyCheck?
    @State private var checking = false
    @State private var saveFailed = false
    @State private var removeFailed = false
    @State private var signInError: String?
    @State private var signingIn = false
    @FocusState private var editing: Bool
    @Environment(\.webAuthenticationSession) private var webAuth
    @Environment(AppModel.self) private var model
    /// Whose Hugging Face sign-in is in use; nil with a pasted token.
    @State private var account: String?

    private var isHub: Bool { provider.id == HuggingFace.id }
    /// What the provider calls what's pasted.
    private var noun: String { isHub ? "token" : "key" }

    var body: some View {
        List {
            Section {
                HStack(spacing: 14) {
                    AgentGlyph(key: provider.id, size: 40)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(provider.name).font(.ui(.title3).weight(.semibold))
                        Text(provider.blurb).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                    }
                }
                .padding(.vertical, 4)
                // Said before anything is pasted, not when it's saved.
                if !saved, !model.allows(.deviceModels) {
                    PlusRow(feature: .deviceModels, words: signsIn ? "Signing in or adding a \(noun) comes with Trek Plus" : "Adding a key comes with Trek Plus")
                }
            }

            if saved {
                Section {
                    Label(savedLine, systemImage: account == nil ? "key.fill" : "person.crop.circle.badge.checkmark")
                        .foregroundStyle(Trek.foreground)
                    if let check { checkRow(check) }
                    if account == nil {
                        Toggle("Sync with iCloud Keychain", isOn: Binding(get: { synced }, set: { on in
                            if PhoneKeys.setSynced(on, for: provider.id) { synced = on }
                        }))
                    }
                    Button {
                        runCheck()
                    } label: {
                        HStack {
                            Text(account == nil ? "Check the \(noun) and its models" : "Check its models")
                            if checking { Spacer(); ProgressView() }
                        }
                    }
                    .disabled(checking)
                    if isHub { Link("See your usage", destination: HuggingFace.usage) }
                    Button(account == nil ? "Remove \(noun)" : "Sign out", role: .destructive) {
                        guard isHub ? HuggingFace.signOut() : PhoneKeys.remove(provider.id) else {
                            removeFailed = true
                            return
                        }
                        PhoneModelLists.forget(provider.id)
                        saved = false
                        account = nil
                        check = nil
                        checking = false
                        removeFailed = false
                    }
                    if removeFailed {
                        Label("The Keychain kept the \(noun). Try again.", systemImage: "exclamationmark.triangle.fill")
                            .font(.ui(.footnote)).foregroundStyle(Trek.failed)
                    }
                } footer: {
                    Text(synced
                         ? "Synced, end-to-end encrypted, to your other Apple devices signed in to iCloud Keychain. Never sent to a paired computer or to Trek."
                         : "Kept on this \(ThisDevice.noun) only: not synced, not in backups, never sent to a paired computer or to Trek.")
                        .font(.ui(.footnote))
                }
            } else {
                if signsIn {
                    Section {
                        Button {
                            if isHub { signInToHub() } else { signIn() }
                        } label: {
                            HStack {
                                Label("Sign in with \(provider.name)", systemImage: "person.crop.circle.badge.checkmark")
                                    .font(.ui(.body).weight(.semibold))
                                if signingIn { Spacer(); ProgressView() }
                            }
                        }
                        .disabled(signingIn)
                        .accessibilityIdentifier("\(provider.id)-sign-in")
                        if let signInError {
                            Label(signInError, systemImage: "exclamationmark.triangle.fill")
                                .font(.ui(.footnote)).foregroundStyle(Trek.failed)
                        }
                    } footer: {
                        Text(isHub
                             ? "Approve Trek on Hugging Face's page. Models run on your account's included credits, then at Hugging Face's prices. Nothing to copy."
                             : "Approve Trek in OpenRouter's page and it hands this \(ThisDevice.noun) a key on your account, paid from your OpenRouter credits. Nothing to copy.")
                            .font(.ui(.footnote))
                    }
                }
                Section {
                    SecureField(provider.keyPrompt, text: $key)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .textContentType(.password)
                        .focused($editing)
                        .onSubmit(save)
                        .accessibilityIdentifier("api-key")
                    Toggle("Sync with iCloud Keychain", isOn: $sync)
                    Button("Save \(noun)", action: save)
                        .disabled(key.trimmingCharacters(in: .whitespaces).isEmpty)
                    if saveFailed {
                        Label("The Keychain didn't take the \(noun). Try again.", systemImage: "exclamationmark.triangle.fill")
                            .font(.ui(.footnote)).foregroundStyle(Trek.failed)
                    }
                    if let url = URL(string: provider.keysPage) {
                        Link("Get a \(noun) at \(url.host() ?? provider.keysPage)", destination: url)
                    }
                } header: {
                    Text(signsIn ? "Or paste a \(noun)" : "API key")
                } footer: {
                    Text(sync
                         ? "Synced, end-to-end encrypted, to your other Apple devices with iCloud Keychain."
                         : "Kept on this \(ThisDevice.noun)'s Keychain only: not synced, not backed up. Never sent to a paired computer or to Trek.")
                        .font(.ui(.footnote))
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle(provider.name)
        .navigationBarTitleDisplayMode(.inline)
        .onAppear {
            saved = PhoneKeys.has(provider.id)
            synced = saved && PhoneKeys.isSynced(provider.id)
            account = isHub ? HuggingFace.account?.name : nil
        }
    }

    /// The providers that hand over a key, or a token, from a page of theirs.
    private var signsIn: Bool { isHub || provider.id == "openrouter" }

    private var savedLine: String {
        let n = PhoneModelLists.models(for: provider).count
        if let account { return "Signed in as \(account)" + (n > 0 ? " · \(n) model\(n == 1 ? "" : "s")" : "") }
        let noun = noun.prefix(1).uppercased() + noun.dropFirst()
        return n > 0 ? "\(noun) saved · \(n) model\(n == 1 ? "" : "s") in the model menu" : "\(noun) saved"
    }

    @ViewBuilder private func checkRow(_ check: PhoneKeyCheck) -> some View {
        switch check {
        case .works(let n):
            Label("It works\(n > 0 ? ": \(n) model\(n == 1 ? "" : "s")" : "")", systemImage: "checkmark.circle.fill")
                .foregroundStyle(Trek.done)
        case .refused(let why):
            Label(why, systemImage: "xmark.octagon.fill").foregroundStyle(Trek.failed)
        case .unchecked(let why):
            Label(why, systemImage: "wifi.exclamationmark").foregroundStyle(Trek.muted)
        }
    }

    private func save() {
        guard !key.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        // Adding a key is Plus: the paywall, and what was typed stays in the field.
        guard model.allows(.deviceModels) else { return model.askForPlus(.deviceModels) }
        saved = PhoneKeys.save(key, for: provider.id, synced: sync)
        saveFailed = !saved
        guard saved else { return }
        synced = sync
        key = ""
        editing = false
        runCheck()
    }

    private func runCheck() {
        guard let key = PhoneKeys.key(provider.id) else { return }
        checking = true
        let id = provider.id
        Task {
            defer { checking = false }
            var key = key
            // A sign-in's token is renewed first when it's due: then that one is the saved key.
            if id == HuggingFace.id {
                do { key = try await HuggingFace.token() ?? key } catch {
                    check = .unchecked(error.localizedDescription)
                    return
                }
            }
            // The answer counts only while this is still the saved key: one about a key removed or
            // replaced meanwhile is dropped, its list with it.
            let current: @Sendable () -> Bool = { [key] in PhoneKeys.key(id) == key }
            let result = await PhoneKeyCheck.run(provider, key: key, keep: current)
            guard current() else { return }
            check = result
            // A new model list: the model menu changes.
            NotificationCenter.default.post(name: PhoneKeys.changed, object: provider.id)
        }
    }

    private func signIn() {
        guard model.allows(.deviceModels) else { return model.askForPlus(.deviceModels) }
        let request: OpenRouterSignIn.Request
        do {
            request = try OpenRouterSignIn.begin()
        } catch {
            signInError = error.localizedDescription
            return
        }
        signingIn = true
        signInError = nil
        Task {
            defer { signingIn = false }
            do {
                let callback = try await webAuth.authenticate(using: request.url, callbackURLScheme: OpenRouterSignIn.callbackScheme)
                switch OpenRouterSignIn.code(from: callback, state: request.state) {
                case .failure(let e): signInError = e.message
                case .success(let code):
                    let key = try await OpenRouterSignIn.key(code: code, verifier: request.verifier)
                    saved = PhoneKeys.save(key, for: provider.id, synced: sync)
                    synced = sync
                    if saved { runCheck() } else { signInError = "The Keychain didn't take the key. Try again." }
                }
            } catch let e as ASWebAuthenticationSessionError where e.code == .canceledLogin {
                // Closed by the user: nothing to say.
            } catch {
                signInError = error.localizedDescription
            }
        }
    }
}

extension ProviderKeyView {
    fileprivate func signInToHub() {
        guard model.allows(.deviceModels) else { return model.askForPlus(.deviceModels) }
        signingIn = true
        signInError = nil
        let web = webAuth
        Task {
            defer { signingIn = false }
            do {
                var attempt = try HuggingFace.Attempt()
                let callback = try await LoopbackSignIn.run(web: web, path: HuggingFace.callbackPath, state: attempt.state) { port in
                    attempt.redirect = "http://127.0.0.1:\(port)\(HuggingFace.callbackPath)"
                    return attempt.url()
                }
                try await HuggingFace.finish(attempt, callback: callback)
                saved = true
                synced = false
                account = HuggingFace.account?.name
                runCheck()
            } catch is CancellationError {
                // Closed by the user: nothing to say.
            } catch {
                signInError = error.localizedDescription
            }
        }
    }
}

/// Where Apple's on-device model stands on this phone, as Settings shows it; nil where the
/// hardware can't run it (nothing is shown then).
enum OnDeviceStatus: Equatable {
    case ready, turnedOff, downloading

    var words: String {
        switch self {
        case .ready: "Ready"
        case .turnedOff: "Turn on Apple Intelligence in Settings to use it"
        case .downloading: "The model is downloading"
        }
    }

    static var current: OnDeviceStatus? {
        #if canImport(FoundationModels)
        switch SystemLanguageModel.default.availability {
        case .available: return .ready
        case .unavailable(.appleIntelligenceNotEnabled): return .turnedOff
        case .unavailable(.modelNotReady): return .downloading
        default: return nil
        }
        #else
        return nil
        #endif
    }
}
