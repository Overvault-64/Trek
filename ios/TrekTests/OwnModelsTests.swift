import Foundation
import Testing
@testable import Trek

/// A server of the user's own, and Hugging Face: addresses and what's said when one doesn't
/// answer, the search's reading of the Hub, gated downloads, and the account.
@MainActor
struct OwnModelsTests {
    // MARK: Addresses

    @Test func anAddressIsReadAsItsTyped() throws {
        let good = ["192.168.1.20:11434": "http://192.168.1.20:11434/v1", "studio.local:1234": "http://studio.local:1234/v1",
                    "mac-studio:8080/": "http://mac-studio:8080/v1", "llm.example.com": "https://llm.example.com/v1",
                    " https://llm.example.com/api/v2/ ": "https://llm.example.com/api/v2", "http://100.101.1.2:11434/v1/chat/completions": "http://100.101.1.2:11434/v1",
                    "HTTPS://LLM.Example.com/v1/models?x=1#y": "https://llm.example.com/v1", "http://[fd00::2]:8080": "http://[fd00::2]:8080/v1",
                    "box.tail1234.ts.net": "http://box.tail1234.ts.net/v1"]
        for (typed, base) in good { #expect(try CustomServers.address(typed) == base, "\(typed)") }
        for typed in ["", "  ", "my server", "ftp://192.168.1.2", "http://llm.example.com", "http://8.8.8.8:11434", "http://100.128.0.1", "http://172.32.0.1",
                      "https://ada:word@llm.example.com", "http://192.168.1.20.example.com", "http://localhost.example.com", "http://"] {
            #expect(throws: CustomServers.BadAddress.self, "\(typed)") { try CustomServers.address(typed) }
        }
    }

    @Test func plainHTTPIsForTheUsersOwnNetworkOnly() {
        for h in ["localhost", "127.0.0.1", "10.1.2.3", "172.16.0.1", "172.31.255.1", "192.168.0.9", "169.254.3.4", "100.64.0.1", "100.127.255.254", "::1", "fd7a:115c:a1e0::1", "fe80::1",
                  "printer", "a.local", "a.lan", "a.home.arpa", "a.internal", "a.b.ts.net"] { #expect(CustomServers.isLocal(h), "\(h)") }
        for h in ["example.com", "100.63.0.1", "100.128.0.1", "172.15.0.1", "172.32.0.1", "192.169.0.1", "11.0.0.1", "2606:4700::1", "3232235777", "0x08080808", "010.8.8.8", "10.1", "0xa.0.0.1", "evil-ts.net", "a.local.example.com"] { #expect(!CustomServers.isLocal(h), "\(h)") }
    }

    /// The same places iOS itself lets plain http go: an address Trek takes must not then be
    /// stopped by App Transport Security.
    @Test func theAppMayReachEveryAddressItTakes() throws {
        let ats = try #require(Bundle.main.infoDictionary?["NSAppTransportSecurity"] as? [String: Any])
        let domains = try #require(ats["NSExceptionDomains"] as? [String: [String: Any]])
        #expect(ats["NSAllowsLocalNetworking"] as? Bool == true && ats["NSAllowsArbitraryLoads"] == nil)
        #expect(Set(domains.keys) == ["ts.net", "100.64.0.0/10", "fd7a:115c:a1e0::/48", "lan", "home.arpa", "internal"])
        #expect(domains.values.allSatisfy { $0["NSExceptionAllowsInsecureHTTPLoads"] as? Bool == true })
    }

    @Test func aKeyIsForTheAddressItWasGivenWith() {
        let a = "https://llm.example.com/v1"
        #expect(CustomServers.origin(a) == CustomServers.origin("https://llm.example.com/other"))
        for b in ["http://llm.example.com/v1", "https://llm.example.com:8443/v1", "https://llm.example.org/v1"] { #expect(CustomServers.origin(a) != CustomServers.origin(b)) }
    }

    // MARK: The check

    private func check(_ status: Int, _ body: String, key: String = "") async -> CustomServerCheck {
        let host = "llm-\(UUID().uuidString.prefix(8).lowercased()).example"
        StubWeb.on(host) { req, web in
            #expect(req.url?.path() == "/v1/models" && req.value(forHTTPHeaderField: "Authorization") == (key.isEmpty ? nil : "Bearer \(key)"))
            web.respond(status: status, body: body)
        }
        return await CustomServerCheck.run("https://\(host)/v1", key: key, session: StubWeb.session())
    }

    @Test func aTestSaysWhatItFound() async {
        let list = #"{"data":[{"id":"qwen3:8b"},{"id":"lab/models/gemma-4.gguf"},{"id":"nomic-embed-text"}]}"#
        guard case .works(let models) = await check(200, list) else { Issue.record("it answers"); return }
        #expect(models.map(\.id).contains("qwen3:8b") && models.contains { $0.label == "gemma-4" }, "named as the server names them")
        #expect(await check(200, #"{"data":[]}"#) == .noList)
        #expect(await check(404, "404 page not found") == .noList)
        func words(_ c: CustomServerCheck) -> String { if case .failed(let w) = c { w } else { "" } }
        #expect(words(await check(200, "<html>")).contains("web page"))
        #expect(words(await check(401, "")).contains("wants a key"))
        let key = "made-\(UUID().uuidString)"
        let refused = words(await check(401, "", key: key))
        #expect(refused.contains("refused this key") && !refused.contains(key))
        #expect(words(await check(502, "")).contains("502"))
        #expect(CustomServerCheck.words(URLError(.cannotConnectToHost), place: "192.168.1.2:11434", host: "192.168.1.2").contains("other devices"))
        #expect(CustomServerCheck.words(URLError(.notConnectedToInternet), place: "192.168.1.2:11434", host: "192.168.1.2").contains("Local Network"))
    }

    @Test func aServerIsAnAgentOfItsOwnAndItsKeyGoesWithIt() {
        let s = CustomServer(name: "Lab", baseURL: "http://192.168.7.7:11434/v1", typed: ["typed:1"])
        CustomServers.save(s)
        #expect(CustomServers.server(agent: s.agentKey) == s && s.models.map(\.id) == ["typed:1"] && s.logo == "ollama")
        #expect(PhoneAgents.agent(for: s)?.name == "Lab" && PhoneAgents.provider(for: s.agentKey) != nil, "no key needed")
        #expect(AppModel.isDeviceModel(s.agentKey, onPhone: true), "with Plus, as every provider")
        // Its own yes, for that address, said as what it is.
        let r = SharingRecipient.onPhone(key: s.agentKey, name: s.name)
        #expect(r.id == "phone:server:192.168.7.7:11434" && r.nearby)
        #expect(SharingWords(r, machine: "").computer.contains("a server on your own network"))
        #expect(PhoneKeys.save("made-\(UUID().uuidString)", for: s.keyName) && PhoneKeys.has(s.keyName))
        #expect(CustomServers.remove(s))
        #expect(!PhoneKeys.has(s.keyName) && CustomServers.server(s.id) == nil && PhoneAgents.provider(for: s.agentKey) == nil)
    }

    // MARK: Searching the Hub

    private func repo(_ change: [String: Any] = [:], type: String = "qwen3", template: String? = "{{ enable_thinking }}<tool_call>") -> [String: Any] {
        var r: [String: Any] = ["id": "someone/Qwen9-4B-Instruct-4bit", "sha": String(repeating: "a", count: 40), "gated": false, "pipeline_tag": "text-generation",
                                "cardData": ["license": "apache-2.0"], "safetensors": ["parameters": ["U32": 4_000_000_000, "BF16": 1_000_000]],
                                "siblings": ["config.json", "model.safetensors", "tokenizer.json"].map { ["rfilename": $0] }]
        var config: [String: Any] = ["model_type": type, "quantization_config": ["bits": 4]]
        if let template { config["tokenizer_config"] = ["chat_template": template] }
        r["config"] = config
        for (k, v) in change { r[k] = v }
        return r
    }

    @Test func aModelFromTheHubIsPinnedSizedAndLicensed() async throws {
        let m = try #require(await HubSearch.read(repo()))
        #expect(m.name == "Qwen9 4B Instruct 4bit" && m.revision.count == 40 && m.license == "Apache-2.0" && m.blurb == "By someone")
        #expect(m.bytes == 2_252_000_000, "4 bits and a half for each weight, 2 bytes for the rest")
        #expect(m.thinking && !m.vision && !m.gated && !LocalModels.isRecommended(m))
        #expect(LocalModels.fits(m, budget: 4_000_000_000) && !LocalModels.fits(m, budget: 3_000_000_000))
        #expect(await HubSearch.read(repo(["gated": "manual"]))?.gated == true)
        #expect(await HubSearch.read(repo(["cardData": ["license": "other", "license_name": "lab-terms", "license_link": "https://lab.example/terms"]]))?.licenseURL == "https://lab.example/terms")
        #expect(await HubSearch.read(repo(["cardData": [String: Any]()]))?.license == "No licence stated")
    }

    /// A model the device can't run says so where Get would be, before any account is asked for.
    /// A device's budget is what iOS gives the app and never more than its memory, so 17 GB fits
    /// no iPhone or iPad. (Screenshots can pretend to more with `-TrekDeviceMemory`.)
    @Test func aModelTooBigForTheDeviceSaysSoInPlaceOfGet() {
        let gb: Int64 = 1_073_741_824
        func offer(_ bytes: Int64, gated: Bool = false, read: Int64? = nil, connected: Bool = false, _ budget: Int64) -> LocalModelsView.Offer {
            let m = LocalModel(id: "someone/Large", name: "Large", revision: String(repeating: "a", count: 40), bytes: bytes, use: .chat, blurb: "By someone",
                               license: "MIT", licenseURL: "https://huggingface.co/someone/Large", family: "qwen3", gated: gated)
            return .init(m, known: false, read: read, connected: connected, budget: budget)
        }
        let large: Int64 = 17_000_000_000
        for memory in [6, 8, 12, 16] as [Int64] {
            for left in [0, 3 * gb, 40 * gb] {
                let budget = LocalModels.budget(physical: memory * gb, left: left, used: 200_000_000)
                #expect(budget <= memory * gb)
                #expect(offer(large, read: large, budget) == .tooBig, "\(memory) GB")
                #expect(offer(large, budget) == .tooBig, "before its exact size is read too")
                #expect(offer(large, gated: true, read: large, budget) == .tooBig, "signing in wouldn't make it fit")
            }
        }
        #expect(offer(large, read: large, LocalModels.budget(physical: 128 * gb, left: 0, used: 0)) == .get)

        let phone = LocalModels.budget(physical: 8 * gb, left: 0, used: 0)
        #expect(offer(2_000_000_000, read: 2_000_000_000, phone) == .get)
        #expect(offer(2_000_000_000, phone) == .reading)
        #expect(offer(0, read: 0, phone) == .unknown, "no Get for what can't be measured")
        #expect(offer(2_000_000_000, gated: true, read: 2_000_000_000, phone) == .gated)
        #expect(offer(2_000_000_000, gated: true, read: 2_000_000_000, connected: true, phone) == .get)
    }

    @Test func aKeyFieldSaysWhatGoesInItOnce() {
        for p in PhoneCatalog.providers {
            let words = p.keyPrompt.lowercased()
            for w in ["api key", "access token"] { #expect(words.components(separatedBy: w).count <= 2, "\(p.name): \(p.keyPrompt)") }
        }
        #expect(PhoneCatalog.huggingFace.keyPrompt == "Access token (hf_…)")
        #expect(PhoneCatalog.provider("mistral")?.keyPrompt == "API key" && PhoneCatalog.provider("openai")?.keyPrompt == "API key (sk-…)")
    }

    @Test func onlyWhatTheRuntimeRunsIsOffered() async {
        #expect(await HubSearch.read(repo(type: "an-architecture-nobody-has")) == nil)
        #expect(await HubSearch.read(repo(template: nil)) == nil, "no way to talk to it")
        #expect(await HubSearch.read(repo(["pipeline_tag": "text-to-speech"])) == nil)
        #expect(await HubSearch.read(repo(["sha": "main"])) == nil, "no commit to pin")
        #expect(await HubSearch.read(repo(["id": "../../elsewhere"])) == nil)
        #expect(await HubSearch.models(from: Data("nonsense".utf8)).isEmpty)
        #expect(await HubSearch.read(repo(["siblings": [["rfilename": "config.json"]]])) == nil, "no weights")
        for m in LocalModels.catalogue { #expect(await HubSearch.read(repo(["pipeline_tag": NSNull()], type: m.family)) != nil, "\(m.family) is one the runtime knows") }
    }

    @Test func aPastedLinkIsARepositoryToFind() {
        #expect(HubSearch.terms("https://huggingface.co/mlx-community/Qwen3-4B-4bit/tree/main") == "mlx-community/Qwen3-4B-4bit")
        #expect(HubSearch.terms("  gemma 4 ") == "gemma 4")
        let url = HubSearch.url("a&b=c").absoluteString
        #expect(url.hasPrefix("https://huggingface.co/api/models?filter=mlx") && url.contains("search=a%26b%3Dc"))
    }

    @Test func aModelFromASearchIsKeptUntilItsDeleted() async throws {
        var m = try #require(await HubSearch.read(repo(["id": "someone/kept-\(UUID().uuidString.prefix(6))"])))
        LocalModels.add(m)
        #expect(LocalModels.entry(m.id) == m && LocalModels.all.count == LocalModels.catalogue.count + LocalModels.added.count)
        m.revision = String(repeating: "b", count: 40)
        LocalModels.add(m)
        #expect(LocalModels.entry(m.id)?.revision == m.revision && LocalModels.added.count { $0.id == m.id } == 1)
        LocalModels.forget(m.id)
        #expect(LocalModels.entry(m.id) == nil)
        LocalModels.add(LocalModels.catalogue[0])
        #expect(!LocalModels.added.contains { $0.id == LocalModels.catalogue[0].id }, "a recommended one keeps its own commit")
    }

    @Test func aModelOnThisDeviceIsntACloudService() {
        #expect(SharingRecipient.onPhone(key: PhoneAgents.local, name: "Hugging Face").onDevice)
        let hub = SharingRecipient.onPhone(key: "direct:huggingface", name: "Hugging Face")
        #expect(!hub.onDevice && hub.id == "phone:hugging face")
        #expect(SharingWords(hub, machine: "").agent.contains("the company that runs the model"))
    }

    // MARK: The account

    @Test func huggingFacesSignInIsTreksOwnClientWithNoSecret() throws {
        var a = try SignInAttempt(HuggingFaceSignIn())
        a.redirect = "http://127.0.0.1:50000/callback"
        let q = Dictionary(uniqueKeysWithValues: (URLComponents(url: a.url(), resolvingAgainstBaseURL: false)?.queryItems ?? []).map { ($0.name, $0.value ?? "") })
        #expect(a.url().absoluteString.hasPrefix("https://huggingface.co/oauth/authorize?") && q["client_id"] == "https://trekdesktop.com/.well-known/oauth-cimd")
        #expect(q["scope"]?.contains("inference-api") == true && q["code_challenge"] == OpenRouterSignIn.challenge(a.verifier) && q["code_challenge_method"] == "S256")
        #expect(try a.code(URL(string: "\(a.redirect)?code=c&state=\(a.state)")!) == "c")
        #expect(throws: PhoneProviderError.self) { try a.code(URL(string: "\(a.redirect)?code=c&state=other")!) }
        #expect(throws: PhoneProviderError.self) { try a.code(URL(string: "\(a.redirect)?error=access_denied&state=\(a.state)")!) }
    }
}
