import Foundation
import Network

/// Where a sign-in page hands its one-time code back to the app: `http://127.0.0.1:<port>/<path>`,
/// the callback native apps use (RFC 8252 §7.3) and the only kind OpenAI takes from an open-source
/// app. It listens on this device alone (127.0.0.1, never the network), from just before the
/// browser sheet opens until the sign-in ends, and takes one request: the one `accepts` says is
/// this sign-in's (its `state`). Anything else gets a 404 and changes nothing.
///
/// The answer sends the browser on to `then` (the sheet's own callback scheme), which closes the
/// sheet; the code itself never goes in that address.
///
/// iOS takes a stopped app's sockets away (the user went to a password manager and came back), so
/// `revive` listens again at the same port when the app is back in front.
nonisolated final class LoopbackListener: @unchecked Sendable {
    let path: String
    private let then: URL
    private let accepts: @Sendable (URL) -> Bool
    private let queue = DispatchQueue(label: "dev.trek.loopback")

    // All below: only on `queue`.
    private var listener: NWListener?
    private var port: UInt16 = 0
    private var connections: [ObjectIdentifier: NWConnection] = [:]
    private var result: Result<URL, Error>?
    private var waiter: CheckedContinuation<URL, Error>?
    private var stopped = false

    /// The longest request head read: an authorization code and its neighbours are far shorter.
    static let maxHead = 16_384

    init(path: String, then: URL, accepts: @escaping @Sendable (URL) -> Bool) {
        self.path = path
        self.then = then
        self.accepts = accepts
    }

    /// Listens on a free port and says which; or on `wanted`, and throws when that one is taken.
    func start(on wanted: UInt16? = nil) async throws -> UInt16 {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<UInt16, Error>) in
            queue.async { self.listen(on: wanted) { c.resume(with: $0) } }
        }
    }

    /// Listens again at the same port, if it did before and is still waiting. The old socket goes
    /// first, dead or not: iOS doesn't always say that it took it. The port is free only once that
    /// socket has closed, a moment after it's told to.
    func revive() {
        queue.async { [weak self] in
            guard let self else { return }
            guard !self.stopped, self.result == nil, self.port != 0, let old = self.listener else { return }
            self.listener = nil
            old.newConnectionHandler = nil
            let again = Once()
            old.stateUpdateHandler = { [weak self] state in
                if case .cancelled = state, again.first() { self?.relisten(tries: 10) }
            }
            old.cancel()
            // A listener that had already failed may not say it closed.
            self.queue.asyncAfter(deadline: .now() + 0.3) { [weak self] in
                if again.first() { self?.relisten(tries: 10) }
            }
        }
    }

    /// The callback's address, whenever it comes. Throws when `stop` or the task's end comes first.
    func callback() async throws -> URL {
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (c: CheckedContinuation<URL, Error>) in
                queue.async {
                    if let result = self.result { return c.resume(with: result) }
                    if self.stopped || self.waiter != nil { return c.resume(throwing: CancellationError()) }
                    self.waiter = c
                }
            }
        } onCancel: { self.stop() }
    }

    /// What came back, if it has: the sheet may close a moment after it did.
    func arrived() async -> URL? {
        await withCheckedContinuation { c in queue.async { c.resume(returning: try? self.result?.get()) } }
    }

    /// It stopped listening by itself (its port couldn't be had back).
    var failed: Bool {
        queue.sync { if case .failure(let e)? = result { !(e is CancellationError) } else { false } }
    }

    /// Stops listening; a `callback` still waiting throws.
    func stop() {
        queue.async {
            guard !self.stopped else { return }
            self.stopped = true
            self.finish(.failure(CancellationError()))
            self.listener?.cancel()
            self.listener = nil
            // An answer on its way out is let finish.
            self.queue.asyncAfter(deadline: .now() + 1) {
                for c in self.connections.values { c.cancel() }
                self.connections = [:]
            }
        }
    }

    // MARK: On the queue

    private func relisten(tries: Int) {
        guard !stopped, result == nil, listener == nil else { return }
        listen(on: port, again: true) { [weak self] r in
            guard let self, case .failure(let e) = r else { return }
            self.listener?.cancel()
            self.listener = nil
            guard tries > 1 else { return self.finish(.failure(e)) }
            self.queue.asyncAfter(deadline: .now() + 0.2) { self.relisten(tries: tries - 1) }
        }
    }

    /// `again`: at the port it had, whose last socket may not be quite gone. Otherwise a port
    /// someone else listens at is never shared with them.
    private func listen(on wanted: UInt16?, again: Bool = false, _ ready: @escaping @Sendable (Result<UInt16, Error>) -> Void) {
        let params = NWParameters.tcp
        params.allowLocalEndpointReuse = again
        params.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: wanted.flatMap(NWEndpoint.Port.init(rawValue:)) ?? .any)
        let l: NWListener
        do { l = try NWListener(using: params) } catch { return ready(.failure(error)) }
        listener = l
        let said = Once()
        l.stateUpdateHandler = { [weak self, weak l] state in
            switch state {
            case .ready:
                guard let self, let port = l?.port?.rawValue, said.first() else { return }
                self.port = port
                ready(.success(port))
            // "Waiting" is a port that's taken: it isn't waited for here.
            case .failed(let e), .waiting(let e):
                if said.first() { ready(.failure(e)) }
            default: break
            }
        }
        l.newConnectionHandler = { [weak self] c in self?.take(c) }
        l.start(queue: queue)
    }

    private func take(_ c: NWConnection) {
        guard !stopped else { return c.cancel() }
        let id = ObjectIdentifier(c)
        connections[id] = c
        c.start(queue: queue)
        read(c, Data())
        // One that says nothing doesn't stay.
        queue.asyncAfter(deadline: .now() + 15) { [weak self, weak c] in
            c?.cancel()
            self?.connections[id] = nil
        }
    }

    private func read(_ c: NWConnection, _ sofar: Data) {
        c.receive(minimumIncompleteLength: 1, maximumLength: 4096) { [weak self] data, _, done, error in
            guard let self else { return c.cancel() }
            let head = sofar + (data ?? Data())
            if head.range(of: Data("\r\n\r\n".utf8)) != nil { return self.answer(c, String(decoding: head, as: UTF8.self)) }
            guard error == nil, !done, head.count < Self.maxHead else { return c.cancel() }
            self.read(c, head)
        }
    }

    private func answer(_ c: NWConnection, _ head: String) {
        guard result == nil, let url = Self.request(head, port: port), url.path() == path, accepts(url) else {
            return reply(c, "404 Not Found", nil)
        }
        reply(c, "302 Found", then)
        finish(.success(url))
    }

    /// The address a request asked for, when it's a GET to this listener by its own name (a page
    /// elsewhere that points its own name at 127.0.0.1 doesn't get in).
    static func request(_ head: String, port: UInt16) -> URL? {
        let lines = head.components(separatedBy: "\r\n")
        let words = (lines.first ?? "").split(separator: " ")
        guard words.count == 3, words[0] == "GET", words[1].hasPrefix("/"), words[2].hasPrefix("HTTP/1.") else { return nil }
        let host = lines.dropFirst().first { $0.lowercased().hasPrefix("host:") }?.dropFirst(5).trimmingCharacters(in: .whitespaces)
        guard host == "127.0.0.1:\(port)" else { return nil }
        return URL(string: "http://127.0.0.1:\(port)\(words[1])")
    }

    private func reply(_ c: NWConnection, _ status: String, _ location: URL?) {
        var head = "HTTP/1.1 \(status)\r\nContent-Length: 0\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n"
        if let location { head += "Location: \(location.absoluteString)\r\n" }
        c.send(content: Data((head + "\r\n").utf8), contentContext: .finalMessage, isComplete: true, completion: .contentProcessed { _ in })
    }

    private func finish(_ r: Result<URL, Error>) {
        guard result == nil else { return }
        result = r
        waiter?.resume(with: r)
        waiter = nil
    }

    /// True the first time only (always asked on the listener's queue).
    private final class Once: @unchecked Sendable {
        private var done = false
        func first() -> Bool { defer { done = true }; return !done }
    }
}
