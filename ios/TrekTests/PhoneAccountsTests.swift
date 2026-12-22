import Foundation
import Testing
@testable import Trek

/// Signing in to services and having several accounts of one (docs/PHONE_STANDALONE.md,
/// "Accounts"): which account is which, the tokens renewed once at a time, limits and usage.
/// Every token and key is made here as the test runs; every service is `StubWeb`.
@MainActor
@Suite(.serialized)
struct PhoneAccountsTests {
    nonisolated private static func made(_ what: String) -> String { "made-\(what)-\(UUID().uuidString.lowercased())" }
    nonisolated private static func json(_ o: Any) -> String { String(decoding: (try? JSONSerialization.data(withJSONObject: o)) ?? Data(), as: UTF8.self) }
    private static func slot(_ provider: String) -> String { "\(provider)#t\(UUID().uuidString.prefix(8).lowercased())" }

    private static func drop(_ names: String...) {
        for n in names {
            SignIns.forget(n)
            PhoneKeys.remove(n)
            PhoneModelLists.forget(n)
            AccountLabels.set(nil, for: n)
        }
    }

    nonisolated private static let kilo = "uts.kiloapps.io", gateway = "ai-gateway.kilo.ai"

    nonisolated private static func issued(_ run: String, _ refresh: String?, profile: String = "p", expires: Int = 600) -> String {
        var o: [String: Any] = ["issued_tokens": [["scope": KiloSignIn.run, "access_token": run, "expires_in": expires],
                                                  ["scope": KiloSignIn.read, "access_token": profile, "expires_in": expires]]]
        o["refresh_token"] = refresh
        return json(o)
    }

    // MARK: Which is which

    @Test func theFirstAccountKeepsThePlainNameAndTheNextGetsASlot() {
        #expect(AccountKey.next(for: "openrouter", taken: ["groq"]) == "openrouter")
        let second = AccountKey.next(for: "openrouter", taken: ["openrouter"])
        #expect(second.hasPrefix("openrouter#") && AccountKey.base(second) == "openrouter" && AccountKey.slot(second)?.isEmpty == false)
        let later = AccountKey.next(for: "openrouter", taken: ["openrouter", second], now: Date().addingTimeInterval(60))
        #expect(second < later, "oldest first")
        #expect(PhoneCatalog.provider(agent: "direct:\(second)")?.id == "openrouter")
        #expect(AgentLogo.asset("direct:\(second)") == AgentLogo.asset("direct:openrouter"))
    }

    @Test func anAccountIsCalledWhatTheUserSaysThenWhoItIs() {
        var a = PhoneAccount(name: "kilo", provider: "kilo"), b = PhoneAccount(name: "kilo#a", provider: "kilo", who: "ada@example.com", signedIn: true)
        #expect(a.title(among: [a]) == "Your key" && a.title(among: [b, a]) == "Default" && b.title(among: [a, b]) == "ada@example.com")
        b.who = nil
        #expect(b.title(among: [a, b]) == "Account 2")
        a.label = "Work"
        #expect(a.title(among: [a, b]) == "Work")
        let name = Self.slot("kilo")
        AccountLabels.set("  \(String(repeating: "x", count: 40)) ", for: name)
        #expect(AccountLabels.label(name)?.count == AccountLabels.longest)
        AccountLabels.set("  ", for: name)
        #expect(AccountLabels.label(name) == nil)
        #expect(AccountLabels.short("ada@example.com") == "ada" && AccountLabels.short("A very long account name") == "A very long a…")
    }

    @Test func eachAccountIsAnAgentWithItsOwnKeyAndTheChosenOneIsFirst() {
        let one = Self.slot("groq"), two = "\(one)z", keys = (Self.made("key"), Self.made("key"))
        PhoneKeys.save(keys.0, for: one)
        PhoneKeys.save(keys.1, for: two)
        for n in [one, two] { PhoneModelLists.store([ModelOption(id: "llama", label: "Llama")], for: n) }
        AccountLabels.set("Second", for: two)
        AccountDefaults.set(two, for: "groq")
        let mine = PhoneAccount.of("groq").filter { [one, two].contains($0.name) }
        #expect(mine.map(\.name) == [two, one] && mine[0].label == "Second")
        let agents = PhoneAgents.available().filter { ["direct:\(one)", "direct:\(two)"].contains($0.key) }
        #expect(agents.map(\.key) == ["direct:\(two)", "direct:\(one)"] && agents[0].account == "Second")
        #expect((PhoneAgents.provider(for: "direct:\(one)") as? OpenAIChatProvider)?.key == keys.0)
        #expect((PhoneAgents.provider(for: "direct:\(two)") as? OpenAIChatProvider)?.key == keys.1)
        AccountDefaults.set(nil, for: "groq")
        Self.drop(one, two)
        #expect(PhoneAgents.provider(for: "direct:\(one)") == nil)
    }

    @Test func theMenuShowsAServiceOnceHoweverManyAccounts() {
        func agent(_ key: String, _ account: String?) -> AgentOption {
            var a = AgentOption(key: key, name: "S", defaultModel: nil, models: [])
            a.account = account
            return a
        }
        let groups = AgentGroup.of([agent("phone:chatgpt#a", "Work"), agent("direct:groq", nil), agent("phone:chatgpt#b", "Own")])
        #expect(groups.map(\.id) == ["phone:chatgpt", "direct:groq"] && groups[0].agents.map(\.key) == ["phone:chatgpt#a", "phone:chatgpt#b"])
    }

    @Test func aYesIsToTheCompanyWhicheverAccountItsOn() {
        let one = SharingRecipient.onPhone(key: "direct:kilo", name: "Kilo"), two = SharingRecipient.onPhone(key: "direct:kilo#a", name: "Kilo")
        #expect(one.id == two.id && one.company == "Kilo")
        let words = SharingWords(one, machine: "")
        #expect(words.computer.contains("on your Kilo account") && words.agent.contains("the company that runs the model"))
        #expect(SharingRecipient.onPhone(key: "phone:chatgpt#a", name: "ChatGPT").chatGPT)
        let router = SharingRecipient.onPhone(key: "direct:openrouter", name: "OpenRouter")
        #expect(router.id != "phone:openrouter" && SharingRecipient.label(id: router.id) == SharingRecipient.label(id: "phone:openrouter"), "asked again, now that it says who it's passed to")
        for p in PhoneCatalog.providers { #expect(SharingRecipient.onPhone(key: p.agentKey, name: p.name).company != nil, "\(p.id) says whose it is") }
    }

    // MARK: The list

    @Test func everyServiceHasItsLogoAndAWayIn() {
        #expect(PhoneCatalog.subscriptions.map(\.id) == ["openrouter", "mistral", "huggingface", "kimi-code", "minimax", "opencode-go", "ollama-cloud", "kilo", "nanogpt"])
        for p in PhoneCatalog.providers {
            #expect(AgentLogo.asset(p.agentKey) != nil, "\(p.id)")
            #expect(p.signsIn || p.takesKey, "\(p.id)")
            #expect(PhoneUsage.page(p.id) != nil, "\(p.id)")
            #expect(p.baseURL.hasPrefix("https://"), "\(p.id)")
        }
        #expect(PhoneCatalog.userAgent.hasPrefix("Trek/"))
        for plan in ComputerPlan.all { #expect(AgentLogo.asset(plan.id) != nil, "\(plan.id)") }
    }

    @Test func aComputersSignInIsAskedForByTheAgentsKeyAlone() {
        let o = ClientMessage.agentSignIn(agent: "claude-code").json(id: "7")
        #expect(o["type"] as? String == "agent_sign_in" && o["agent"] as? String == "claude-code" && o["id"] as? String == "7" && o.count == 3)
        #expect(MacFeature.agentSignIn.rawValue == "agent_sign_in")
    }

    @Test func eachPlansListIsReadAsItComes() {
        func read(_ provider: String, _ list: [[String: Any]]) -> [ModelOption] { PhoneCatalog.models(from: Data(Self.json(["data": list]).utf8), provider: provider) }
        let go = read("opencode-go", [["id": "glm-5", "name": "GLM 5", "type": "chat", "capabilities": ["reasoning": ["effort": ["none", "low", "high"]]]],
                                      ["id": "embed", "name": "E", "type": "embedding"]])
        #expect(go.map(\.label) == ["GLM 5"] && go[0].efforts == ["low", "high"])
        let kilo = read("kilo", [["id": "a/b", "name": "A: B", "supported_parameters": ["reasoning"], "opencode": ["reasoning_options": [["type": "effort", "values": ["high", "low"]]]]],
                                 ["id": "a/c", "name": "A: C", "supported_parameters": ["tools"]]])
        #expect(kilo.map(\.id) == ["a/b", "a/c"] && kilo[0].efforts == ["low", "high"] && kilo[1].efforts == nil)
        #expect(read("minimax", [["id": "MiniMax-M4"], ["id": "speech-3"]]).map(\.label) == ["MiniMax M4"])
        #expect(read("nanogpt", [["id": "x", "name": "X", "reasoning": ["supported_efforts": ["high"]]]]).first?.efforts == ["high"])
    }

    // MARK: Signing in

    @Test func kilosSignInAsksForWhatItsDocsSayAndTakesNoOthersAnswer() throws {
        var a = try SignInAttempt(KiloSignIn())
        a.redirect = SignInAttempt.redirect(port: 50_000)
        let q = Dictionary(uniqueKeysWithValues: (URLComponents(url: a.url(), resolvingAgainstBaseURL: false)?.queryItems ?? []).map { ($0.name, $0.value ?? "") })
        #expect(a.url().host() == Self.kilo && q["client_id"] == "https://trekdesktop.com/.well-known/oauth-cimd" && q["client_secret"] == nil)
        #expect(q["resource"] == "https://ai-gateway.kilo.ai" && q["code_challenge"] == OpenRouterSignIn.challenge(a.verifier) && q["code_challenge_method"] == "S256")
        #expect(!a.url().absoluteString.contains(a.verifier))
        let back = "\(a.redirect)?code=c&state=\(a.state)"
        #expect(try a.code(URL(string: "\(back)&iss=https://uts.kiloapps.io")!) == "c")
        #expect(throws: PhoneProviderError.self) { try a.code(URL(string: back)!) }
        #expect(throws: PhoneProviderError.self) { try a.code(URL(string: "\(back)&iss=https://evil.example")!) }
        #expect(throws: PhoneProviderError.self) { try a.code(URL(string: "\(a.redirect)?code=c&state=x&iss=https://uts.kiloapps.io")!) }
    }

    @Test func signingInAgainIsTheSameAccountAndSomebodyElseIsAnother() async throws {
        let session = StubWeb.session(), who = Box("ada")
        let runs = (Self.made("run"), Self.made("run"), Self.made("run"))
        let next = Box(runs.0)
        StubWeb.on(Self.kilo) { _, web in web.respond(body: Self.issued(next.value, "r")) }
        StubWeb.on(Self.gateway) { _, web in
            web.respond(body: Self.json(["account": ["id": who.value, "email": "\(who.value)@example.com"], "organization": NSNull(), "balance": ["credits": 1]]))
        }
        func signIn(again: String? = nil) async throws -> String {
            var a = try SignInAttempt(KiloSignIn())
            a.redirect = SignInAttempt.redirect(port: 9)
            return try await SignIns.finish(a, callback: URL(string: "\(a.redirect)?code=c&state=\(a.state)&iss=\(KiloSignIn.issuer)")!, again: again, session: session)
        }
        let ada = try await signIn()
        #expect(AccountKey.base(ada) == "kilo" && PhoneKeys.key(ada) == runs.0 && SignIns.record(ada)?.name == "ada@example.com" && !PhoneKeys.isSynced(ada))
        next.value = runs.1
        #expect(try await signIn() == ada, "the same account isn't there twice")
        #expect(PhoneKeys.key(ada) == runs.1)
        who.value = "grace"
        next.value = runs.2
        let grace = try await signIn(again: ada)
        #expect(grace != ada && AccountKey.base(grace) == "kilo", "signed in to somebody else: that's another account")
        #expect(PhoneKeys.key(ada) == runs.1 && PhoneKeys.key(grace) == runs.2)
        #expect(Set(PhoneAccount.of("kilo").filter { [ada, grace].contains($0.name) }.map(\.who)) == ["ada@example.com", "grace@example.com"])
        Self.drop(ada, grace)
    }

    @Test func nanoGPTsKeyIsTreksOwnAndEndedAtNanoGPT() async throws {
        let key = Self.made("key"), session = StubWeb.session(), revoked = Counter()
        var a = try SignInAttempt(NanoGPTSignIn())
        a.redirect = SignInAttempt.redirect(port: 9)
        let verifier = a.verifier
        StubWeb.on("nano-gpt.com") { req, web in
            if req.url?.path() == "/oauth/revoke" {
                if web.form["token"] == key, web.form["client_id"] == "issued" { revoked.add() }
                return web.respond(body: "{}")
            }
            let o = (try? JSONSerialization.jsonObject(with: web.posted)) as? [String: String]
            #expect(o?["code"] == "c" && o?["code_verifier"] == verifier && req.url?.path() == "/api/v1/auth/keys")
            web.respond(body: Self.json(["key": key, "client_id": "issued"]))
        }
        let name = try await SignIns.finish(a, callback: URL(string: "\(a.redirect)?code=c&state=\(a.state)")!, session: session)
        #expect(PhoneKeys.key(name) == key)
        let record = try #require(SignIns.record(name))
        #expect(await NanoGPTSignIn().revoke(record, session: session) && revoked.value == 1)
        Self.drop(name)
    }

    // MARK: Tokens

    private static func record(_ token: String, expires: TimeInterval) -> SignInRecord {
        SignInRecord(name: "ada", token: token, refresh: "r1", expires: Date().addingTimeInterval(expires), subject: "1", profile: "p")
    }

    private static func put(_ r: SignInRecord, _ name: String) {
        SignIns.write(r, name)
        PhoneKeys.save(r.token, for: name)
    }

    @Test func aTokenIsRenewedOnceHoweverManyAskAndItsNextRenewalTokenKept() async throws {
        let name = Self.slot("kilo"), fresh = Self.made("run"), count = Counter(), tokens = SignInTokens(), session = StubWeb.session()
        Self.put(Self.record(Self.made("run"), expires: 30), name)
        StubWeb.on(Self.kilo) { _, web in
            count.add()
            #expect(web.form["grant_type"] == "refresh_token" && web.form["refresh_token"] == "r1" && web.form["client_secret"] == nil)
            web.respond(body: Self.issued(fresh, "r2"))
        }
        let asking = (0..<8).map { _ in Task { try await tokens.token(name, session: session) } }
        for t in asking { #expect(try await t.value == fresh) }
        #expect(count.value == 1 && SignIns.record(name)?.refresh == "r2" && PhoneKeys.key(name) == fresh && SignIns.record(name)?.name == "ada")
        #expect(try await tokens.token(name, session: session) == fresh && count.value == 1)
        #expect(try await tokens.token(name, refused: "an older one", session: session) == fresh && count.value == 1)
        Self.drop(name)
    }

    @Test func aServicesBadMomentSignsNobodyOut() async throws {
        let host = "\(UUID().uuidString.prefix(8).lowercased()).example", status = Box(429), session = StubWeb.session()
        StubWeb.on(host) { _, web in web.respond(status: status.value, body: "{}") }
        let service = HuggingFaceSignIn(site: URL(string: "https://\(host)")!), r = Self.record("old", expires: 60)
        for passing in [408, 429, 503] {
            status.value = passing
            await #expect(throws: PhoneProviderError.self, "\(passing)") { try await service.renew(r, session: session) }
        }
        status.value = 400
        await #expect(throws: SignInFailure.self) { try await service.renew(r, session: session) }
    }

    @Test func aSignInTheServiceEndedStaysToSignInToAgain() async throws {
        let name = Self.slot("kilo"), tokens = SignInTokens(), session = StubWeb.session()
        Self.put(Self.record(Self.made("run"), expires: 1), name)
        StubWeb.on(Self.kilo) { _, web in web.respond(status: 400, body: #"{"error":"invalid_grant"}"#) }
        await #expect(throws: PhoneProviderError.self) { try await tokens.token(name, session: session) }
        let r = SignIns.record(name)
        #expect(r?.ended == true && r?.name == "ada" && r?.token == "" && r?.refresh == nil && !PhoneKeys.has(name))
        #expect(PhoneAccount.of("kilo").first { $0.name == name }?.ended == true)
        #expect(!PhoneAgents.available().contains { $0.key == "direct:\(name)" })
        Self.drop(name)
    }

    /// Kilo ends a sign-in whose renewal token is used twice, so one that may have been used isn't.
    @Test func aRenewalWhoseAnswerWasLostIsntAskedForTwice() async throws {
        let name = Self.slot("kilo"), old = Self.made("run"), count = Counter(), tokens = SignInTokens(), session = StubWeb.session()
        Self.put(Self.record(old, expires: 60), name)
        StubWeb.on(Self.kilo) { _, web in count.add(); web.respond(status: 502, body: "") }
        #expect(try await tokens.token(name, session: session) == old, "used while it lasts")
        #expect(try await tokens.token(name, session: session) == old && count.value == 1)
        await #expect(throws: PhoneProviderError.self) { try await tokens.token(name, refused: old, session: session) }
        #expect(count.value == 1 && SignIns.record(name)?.ended == true)
        Self.drop(name)
    }

    @Test func aRenewalAskedForTooSoonWaitsAndOneThatNeverLeftEndsNothing() async throws {
        let name = Self.slot("kilo"), fresh = Self.made("run"), count = Counter(), waited = Counter(), session = StubWeb.session()
        StubWeb.on(Self.kilo) { _, web in
            count.add()
            if count.value == 1 { web.respond(status: 429, body: "{}") } else { web.respond(body: Self.issued(fresh, "r2")) }
        }
        let r = Self.record("old", expires: 1)
        #expect(try await KiloSignIn(pause: { _ in waited.add() }).renew(r, session: session).token == fresh && waited.value == 1)
        Self.put(r, name)
        StubWeb.off(Self.kilo)
        await #expect(throws: PhoneProviderError.self) { try await SignInTokens().token(name, session: session) }
        #expect(SignIns.record(name)?.refresh == "r1" && SignIns.record(name)?.ended != true, "offline: it can be asked again")
        Self.drop(name)
    }

    @Test func aRefusedSignInsTurnIsSentAgainOnceWithANewToken() async throws {
        let host = "\(UUID().uuidString.prefix(8).lowercased()).example", seen = Counter()
        var p = try #require(PhoneCatalog.provider("opencode-go"))
        p.baseURL = "https://\(host)/v1"
        StubWeb.on(host) { req, web in
            seen.add()
            #expect(req.value(forHTTPHeaderField: "User-Agent")?.hasPrefix("Trek/") == true && req.value(forHTTPHeaderField: "x-opencode-session") == "thread-1")
            if req.value(forHTTPHeaderField: "Authorization") == "Bearer old" { return web.respond(status: 401, body: "{}") }
            web.respond(body: "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n")
        }
        var chat = OpenAIChatProvider(provider: p, key: "k", session: StubWeb.session(), renewed: { $0 == nil ? "old" : "new" })
        chat.conversation = "thread-1"
        #expect(try await Self.say(chat) == "ok" && seen.value == 2)
        seen.reset()
        chat.renewed = { _ in "old" }
        await #expect { try await Self.say(chat) } throws: { $0.localizedDescription.contains("refused the sign-in") }
        #expect(seen.value == 1, "the same token isn't sent twice")
    }

    private static func say(_ p: OpenAIChatProvider) async throws -> String {
        var text = ""
        for try await e in p.answer(model: "m", effort: nil, system: "", messages: [PhoneMessage(role: .user, text: "q")]) { if case .text(let t) = e { text += t } }
        return text
    }

    // MARK: Limits and usage

    @Test func goingTooFastIsntTheLimitUnlessTheAccountSaysItsOut() async throws {
        let host = "\(UUID().uuidString.prefix(8).lowercased()).example", resets = Date().addingTimeInterval(1800)
        var p = try #require(PhoneCatalog.provider("minimax"))
        p.baseURL = "https://\(host)/v1"
        let status = Box(429), out = Box(false)
        StubWeb.on(host) { _, web in web.respond(status: status.value, body: #"{"error":{"message":"slow down"}}"#) }
        let chat = OpenAIChatProvider(provider: p, key: "k", session: StubWeb.session(), usage: { AccountUsage(lines: ["x"], out: out.value, resets: resets) })
        await #expect(throws: PhoneProviderError.self) { try await Self.say(chat) }
        out.value = true
        await #expect { try await Self.say(chat) } throws: { ($0 as? PhoneLimitReached)?.resets == resets }
        out.value = false
        status.value = 402
        await #expect { try await Self.say(chat) } throws: { ($0 as? PhoneLimitReached).map { $0.resets == nil && $0.words.hasPrefix("Your MiniMax plan's usage limit was reached.") } == true }
    }

    @Test func anthropicsCreditRunningOutIsALimitAndItsRateLimitIsnt() {
        let spent = #"{"error":{"type":"invalid_request_error","message":"Your credit balance is too low to access the Anthropic API."}}"#
        #expect(AnthropicProvider.ranOut(status: 400, body: spent) && !AnthropicProvider.ranOut(status: 429, body: "{}"))
        #expect(!AnthropicProvider.ranOut(status: 400, body: #"{"error":{"message":"max_tokens is too large"}}"#))
    }

    @Test func anAccountIsOutUntilItsResetOrForAnHour() {
        let a = "direct:\(Self.slot("kilo"))", now = Date()
        PhoneLimits.mark(a, until: nil, now: now)
        #expect(PhoneLimits.isOut(a, now: now.addingTimeInterval(3500)) && !PhoneLimits.isOut(a, now: now.addingTimeInterval(3700)))
        PhoneLimits.mark(a, until: now.addingTimeInterval(9000), now: now)
        #expect(PhoneLimits.isOut(a, now: now.addingTimeInterval(8000)))
        PhoneLimits.clear(a)
        #expect(!PhoneLimits.isOut(a, now: now))
    }

    @Test func theLastSevenDaysAreCountedPerAccount() {
        let a = "direct:\(Self.slot("kilo"))", now = Date()
        PhoneTally.add(a, tokens: 900, now: now.addingTimeInterval(-9 * 86_400))
        PhoneTally.add(a, tokens: 1000, now: now.addingTimeInterval(-3 * 86_400))
        PhoneTally.add(a, tokens: 500, now: now)
        #expect(PhoneTally.week(a, now: now) == PhoneTally.Week(answers: 2, tokens: 1500))
        #expect(PhoneTally.week("\(a)x").words == nil && PhoneTally.week(a, now: now).words?.hasPrefix("2 answers") == true)
        PhoneTally.forget(a)
    }

    @Test func eachServicesUsageIsReadAsItSaysIt() {
        func read(_ provider: String, _ o: [String: Any]) -> AccountUsage? { PhoneUsage.parse(Data(Self.json(o).utf8), provider: provider) }
        let reset = "2026-12-22T10:00:00.000Z", at = Int64(1_798_020_000_000)
        let mini = read("minimax", ["base_resp": ["status_code": 0], "model_remains": [["current_interval_status": 2, "current_interval_used_percent": 100, "end_time": at,
                                                                                         "current_weekly_status": 3, "current_weekly_used_percent": 4]]])
        #expect(mini?.limits.map(\.label) == ["5-hour limit"] && mini?.out == true && mini?.limits[0].resetsAt == at && mini?.resets == Date(timeIntervalSince1970: Double(at) / 1000))
        let go = read("opencode-go", ["usage": ["rolling": ["percent": 24, "resetsAt": reset, "status": "ok"], "monthly": ["percent": 41, "status": "ok"]]])
        #expect(go?.limits.map(\.percent) == [24, 41] && go?.limits[0].resetsAt != nil && go?.out == false)
        let ollama = read("ollama-cloud", ["included": ["balance_usd": 0, "allowance_usd": 20], "purchased": ["balance_usd": "5"]])
        #expect(ollama?.limits.first?.percent == 100 && ollama?.out == false && ollama?.lines == ["$5.00 of bought credits left"], "bought credits carry on")
        #expect(read("kilo", ["balance": ["credits": 0, "isDepleted": true]])?.out == true)
        #expect(read("nanogpt", ["usd_spendable_balance": 7.5])?.lines == ["$7.50 left"])
        #expect(read("deepseek", ["is_available": true, "balance_infos": [["currency": "CNY", "total_balance": "110.00"]]])?.lines.first?.hasSuffix("110.00 left") == true)
        let router = read("openrouter", ["data": ["usage_monthly": 3.2, "limit": 10, "limit_remaining": 2.5]])
        #expect(router?.lines == ["$3.20 used this month"] && router?.limits.first?.percent == 75)
        for p in PhoneUsage.told {
            #expect(read(p, [:]) == nil && read(p, ["error": "x"]) == nil, "\(p)")
            #expect(PhoneUsage.request(p, token: "t")?.url?.scheme == "https")
        }
    }

    // MARK: ChatGPT

    @Test func aChatGPTThreadStaysOnItsAccountWhenAnotherIsChosen() {
        let id = UUID().uuidString
        let v = ChatGPTVault(box: KeychainBox(service: "dev.trek.tests.\(id)"), activeKey: "tests.chatgpt.\(id)")
        func account(_ name: String) -> ChatGPTAccount {
            ChatGPTAccount(clientID: "\(name)-\(id)", subject: name, email: "\(name)@example.com", idToken: Self.made("id"), accessToken: Self.made("access"),
                           refreshToken: Self.made("refresh"), expires: Date().addingTimeInterval(3600), scopes: ChatGPTSignIn.scopes)
        }
        let work = account("work"), own = account("own")
        for a in [work, own] {
            v.save(a)
            PhoneModelLists.store([ModelOption(id: "gpt-6", label: "GPT-6")], for: ChatGPTAccounts.list(a.id))
        }
        v.setActive(work.id)
        let was = PhoneAgents.pinned(PhoneAgents.chatGPT, v)
        #expect(was == PhoneAgents.chatGPT(work.id))
        // The one it's on has to be signed in to again: nothing goes to the other meanwhile.
        var ended = work
        ended.clearTokens()
        v.save(ended)
        #expect(PhoneAgents.pinned(PhoneAgents.chatGPT, v) == was)
        let left = PhoneAgents.chatGPTAgents(v)
        #expect(left.map(\.account) == ["own@example.com"] && NewThreadStart.choice(agents: left, settings: nil).agent == nil)
        v.save(work)
        v.setActive(own.id)
        #expect(PhoneAgents.pinned(was, v) == was)
        AccountLabels.set("Home", for: ChatGPTAccounts.list(own.id))
        let agents = PhoneAgents.chatGPTAgents(v)
        #expect(agents.map(\.key) == [PhoneAgents.chatGPT(own.id), was] && agents.map(\.account) == ["Home", "work@example.com"])
        #expect(agents.allSatisfy { PhoneAgents.isChatGPT($0.key) } && !PhoneAgents.isChatGPT("direct:openai"))
        AccountLabels.set(nil, for: ChatGPTAccounts.list(own.id))
        for a in [work, own] {
            PhoneModelLists.forget(ChatGPTAccounts.list(a.id))
            v.forget(a.id)
        }
    }

    /// OpenAI dropped the client id, or the user removed the account and signed in again: it comes
    /// back under a new id, and its threads with it.
    @Test func anAccountSignedInToAnewKeepsItsThreads() {
        let id = UUID().uuidString
        let v = ChatGPTVault(box: KeychainBox(service: "dev.trek.tests.\(id)"), activeKey: "tests.chatgpt.\(id)")
        func account(_ client: String, _ subject: String) -> ChatGPTAccount {
            ChatGPTAccount(clientID: "\(client)-\(id)", subject: subject, accessToken: Self.made("access"), scopes: ChatGPTSignIn.scopes)
        }
        func signIn(_ a: ChatGPTAccount) {
            v.save(a)
            v.returned(a)
            v.settle(a.id)
        }
        let first = account("first", "ada"), own = account("own", "ben"), second = account("second", "ada"), third = account("third", "ada")
        signIn(first)
        let early = account("early", "cy")
        signIn(early)
        #expect(v.active()?.id == first.id, "one more doesn't take over, wherever it's listed")
        v.forget(early.id)
        signIn(own)
        let thread = PhoneAgents.pinned(PhoneAgents.chatGPT, v)
        #expect(thread == PhoneAgents.chatGPT(first.id))
        v.forget(first.id)
        #expect(PhoneAgents.pinned(thread, v) == thread && PhoneAgents.pinned(PhoneAgents.chatGPT, v) == PhoneAgents.chatGPT, "not on the other account meanwhile")
        signIn(own)
        #expect(PhoneAgents.pinned(thread, v) == thread, "nor once that one is signed in to again")
        signIn(second)
        #expect(PhoneAgents.pinned(thread, v) == PhoneAgents.chatGPT(second.id))
        v.forget(second.id)
        signIn(third)
        #expect(PhoneAgents.pinned(thread, v) == PhoneAgents.chatGPT(third.id), "and again")
        #expect(PhoneAgents.pinned(PhoneAgents.chatGPT(own.id), v) == PhoneAgents.chatGPT(own.id) && PhoneAgents.pinned("direct:openai", v) == "direct:openai")
        for a in [own, third] { v.forget(a.id) }
    }

    /// The Hugging Face sign-in as it was kept before there could be several accounts.
    @Test func anEarlierHuggingFaceSignInIsStillRead() throws {
        let token = Self.made("token"), refresh = Self.made("refresh")
        let old = Self.json(["name": "ada", "token": token, "refresh": refresh, "expires": 800_000_000])
        let r = try JSONDecoder().decode(SignInRecord.self, from: Data(old.utf8))
        #expect(r.name == "ada" && r.token == token && r.refresh == refresh && r.expires != nil && r.ended == nil)
    }
}

/// A value a stub reads as it answers, and the test changes.
nonisolated private final class Box<T: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var v: T
    init(_ v: T) { self.v = v }
    var value: T {
        get { lock.withLock { v } }
        set { lock.withLock { v = newValue } }
    }
}

nonisolated extension StubWeb {
    /// Nothing answers at `host` any more: a request there never leaves.
    static func off(_ host: String) { on(host) { _, web in web.client?.urlProtocol(web, didFailWithError: URLError(.notConnectedToInternet)) } }
}
