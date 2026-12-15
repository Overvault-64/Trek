import Foundation
import MLXLLM
import MLXLMCommon
import MLXVLM

/// Finding models on Hugging Face beyond the recommended ones: MLX builds whose architecture the
/// runtime in the app knows, with a chat template to talk to them by, each as it was at the commit
/// seen in the search. What's downloaded later is that commit, whatever the repository has by then.
nonisolated enum HubSearch {
    /// How many repositories a search reads.
    static let limit = 100

    static func url(_ query: String) -> URL {
        var c = URLComponents(string: "https://huggingface.co/api/models")!
        c.queryItems = [URLQueryItem(name: "filter", value: "mlx"), URLQueryItem(name: "sort", value: "downloads"),
                        URLQueryItem(name: "limit", value: "\(limit)")]
        let words = terms(query)
        if !words.isEmpty { c.queryItems!.append(URLQueryItem(name: "search", value: words)) }
        for field in ["config", "gated", "sha", "cardData", "downloads", "pipeline_tag", "siblings", "safetensors"] {
            c.queryItems!.append(URLQueryItem(name: "expand[]", value: field))
        }
        return c.url!
    }

    /// What's searched for: the words typed, or the repository a pasted huggingface.co link names.
    static func terms(_ query: String) -> String {
        var q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        for start in ["https://", "http://"] where q.lowercased().hasPrefix(start) { q.removeFirst(start.count) }
        guard q.lowercased().hasPrefix("huggingface.co/") || q.lowercased().hasPrefix("hf.co/") else { return q }
        return q.split(separator: "/").dropFirst().prefix(2).joined(separator: "/")
    }

    /// The models found that run here, most downloaded first. Their sizes are worked out from what
    /// the search says of their weights; `size` reads the real one.
    static func search(_ query: String, session: URLSession = .shared) async throws -> [LocalModel] {
        let data: Data, response: URLResponse
        do { (data, response) = try await session.data(for: URLRequest(url: url(query), timeoutInterval: 20)) } catch let e as URLError {
            if e.code == .cancelled { throw CancellationError() }
            throw PhoneProviderError(message: e.code == .notConnectedToInternet ? "This \(ThisDevice.noun) is offline."
                                     : "Hugging Face couldn't be reached: \(e.localizedDescription)")
        }
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard status == 200 else {
            throw PhoneProviderError(message: status == 429 ? "Hugging Face is getting too many searches from this network. Try again in a few minutes."
                                     : "Hugging Face didn't answer the search (\(status)). Try again.")
        }
        return await models(from: data)
    }

    static func models(from data: Data) async -> [LocalModel] {
        var out: [LocalModel] = []
        for m in (try? JSONSerialization.jsonObject(with: data)) as? [[String: Any]] ?? [] {
            if let model = await read(m) { out.append(model) }
        }
        return out
    }

    /// One repository as a model that runs here, or nil.
    static func read(_ m: [String: Any]) async -> LocalModel? {
        guard let id = m["id"] as? String, id.split(separator: "/").count == 2, !id.contains(".."),
              let sha = m["sha"] as? String, sha.count == 40, sha.allSatisfy(\.isHexDigit),
              let config = m["config"] as? [String: Any], let type = config["model_type"] as? String else { return nil }
        let files = (m["siblings"] as? [[String: Any]] ?? []).compactMap { $0["rfilename"] as? String }
        guard files.contains("config.json"), files.contains(where: { $0.hasSuffix(".safetensors") && !$0.contains("/") && !$0.hasPrefix("adapter") }),
              files.contains("tokenizer.json") else { return nil }
        // Chat models, with pictures or without: not speech, embeddings, translation.
        let pipeline = m["pipeline_tag"] as? String
        guard pipeline == nil || ["text-generation", "image-text-to-text", "any-to-any"].contains(pipeline) else { return nil }
        guard let template = template(config, files: files) else { return nil }
        // The runtime's own answer, so what's offered never runs ahead of what's built in.
        let text = await LLMTypeRegistry.shared.contains(type)
        let pictures = await VLMTypeRegistry.shared.contains(type)
        guard text || pictures else { return nil }
        let sees = pictures && (!text || (pipeline != "text-generation" && files.contains { ["preprocessor_config.json", "processor_config.json"].contains($0) }))
        let card = m["cardData"] as? [String: Any] ?? [:]
        let licence = licence(card, id: id)
        let owner = id.split(separator: "/").first.map(String.init) ?? ""
        return LocalModel(id: id, name: name(id), revision: sha, bytes: weight(m["safetensors"], config: config), use: sees ? .vision : .chat, blurb: "By \(owner)",
                          license: licence.name, licenseURL: licence.url,
                          tools: ToolCallFormat.inferred(fromChatTemplate: template) != nil || (template.contains("tools") && type == "llama"),
                          vision: sees, thinking: thinks(id, template), family: type,
                          gated: isGated(m["gated"]))
    }

    /// Its template can ask it to think, or its name says it does. Naming `<think>` alone isn't it:
    /// a template that only takes old thoughts out does too.
    static func thinks(_ id: String, _ template: String) -> Bool {
        let name = id.lowercased()
        return template.contains("enable_thinking") || ["thinking", "reasoning", "-r1"].contains(where: name.contains)
    }

    /// How large the weights are, from how many numbers of each kind they hold: a quantised one
    /// takes its bits and half a bit more (a scale and an offset for each 64). 0 when it isn't said.
    static func weight(_ v: Any?, config: [String: Any]) -> Int64 {
        guard let counts = (v as? [String: Any])?["parameters"] as? [String: Any] else { return 0 }
        let bits = ((config["quantization_config"] ?? config["quantization"]) as? [String: Any])?["bits"] as? NSNumber
        let sizes: [String: Double] = ["F64": 8, "I64": 8, "F32": 4, "I32": 4, "F16": 2, "BF16": 2, "I16": 2, "U16": 2, "I8": 1, "U8": 1, "BOOL": 1]
        var total = 0.0
        for (kind, n) in counts {
            guard let n = (n as? NSNumber)?.doubleValue else { continue }
            // MLX packs quantised weights into 32-bit words, and the count is of the weights.
            total += n * (kind == "U32" ? bits.map { ($0.doubleValue + 0.5) / 8 } ?? 4 : sizes[kind] ?? 2)
        }
        return Int64(total)
    }

    /// The template the model is talked to by: in its tokenizer's settings, or a file of its own.
    private static func template(_ config: [String: Any], files: [String]) -> String? {
        for place in [config["tokenizer_config"], config["processor_config"]] {
            let t = (place as? [String: Any])?["chat_template"]
            if let s = t as? String { return s }
            if let list = t as? [[String: Any]], let s = (list.first { $0["name"] as? String == "default" } ?? list.first)?["template"] as? String { return s }
        }
        if let s = config["chat_template_jinja"] as? String { return s }
        return files.contains("chat_template.jinja") || files.contains("chat_template.json") ? "" : nil
    }

    /// `false`, or how its owner lets people in: `auto`, `manual`.
    static func isGated(_ v: Any?) -> Bool {
        if let s = v as? String { return s != "false" }
        return (v as? Bool) ?? false
    }

    /// "Qwen3-4B-Instruct-4bit" → "Qwen3 4B Instruct 4bit".
    static func name(_ id: String) -> String {
        (id.split(separator: "/").last.map(String.init) ?? id).replacingOccurrences(of: "-", with: " ").replacingOccurrences(of: "_", with: " ")
    }

    /// The licence as the repository names it, and where to read it: its own link, else its page.
    static func licence(_ card: [String: Any], id: String) -> (name: String, url: String) {
        let page = "https://huggingface.co/\(id)"
        let raw = (card["license"] as? String) ?? (card["license"] as? [String])?.first
        let known = ["apache-2.0": "Apache-2.0", "mit": "MIT", "gemma": "Gemma Terms of Use", "llama3.1": "Llama 3.1 Community", "llama3.2": "Llama 3.2 Community",
                     "llama3.3": "Llama 3.3 Community", "llama4": "Llama 4 Community", "cc-by-nc-4.0": "CC BY-NC 4.0 (not for commercial use)"]
        var name = raw.map { known[$0] ?? $0 } ?? "No licence stated"
        if raw == "other" { name = (card["license_name"] as? String) ?? "The owner's own licence" }
        if let link = card["license_link"] as? String, link.hasPrefix("https://") { return (name, link) }
        return (name, page)
    }

    private struct RemoteFile: Decodable { var type: String; var path: String; var size: Int64 }

    /// What a download of `model` at its commit brings, in bytes.
    static func size(_ model: LocalModel, session: URLSession = .shared) async -> Int64? {
        let url = URL(string: "https://huggingface.co/api/models/\(model.id)/tree/\(model.revision)")!
        guard let (data, response) = try? await session.data(for: URLRequest(url: url, timeoutInterval: 20)),
              (response as? HTTPURLResponse)?.statusCode == 200, let files = try? JSONDecoder().decode([RemoteFile].self, from: data) else { return nil }
        let total = files.filter { $0.type == "file" && LocalModelStore.wanted($0.path) }.reduce(0) { $0 + $1.size }
        return total > 0 ? total : nil
    }
}
