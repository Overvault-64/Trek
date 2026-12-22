// trek-dictate: Apple's newer speech recognizers (SpeechAnalyzer, macOS 26 and later) for Trek's
// dictation. Trek records the microphone and hands the sound over; two recognizers hear it, both
// on this Mac: the transcriber, which writes the take well, and the dictation one, which is
// quicker to its first words and listens for the project's own names. Nothing here opens the
// microphone or a network connection, and no sound or text is kept.
//
// It is compiled for the oldest macOS Trek runs on, against an SDK that knows the framework, so
// one helper serves every Mac: on an older macOS it says `old` and Trek dictates as it did.
//
//   trek-dictate-helper           take after take until stdin closes, or three minutes pass
//                                 without one (Trek starts it again with the next)
//   trek-dictate-helper --probe   print one status line and exit
// stdin, frames of a kind (one byte), a length (four, little-endian) and that many bytes:
//   W {"locale":"en-US"}          load the models for this language, if they're on this Mac
//   S {"id":7,"locale":"en-US","rate":48000,"names":["Cargo.toml"]}   a take starts (without
//                                 the language's model it fails, and macOS is asked to fetch it)
//   A 32-bit floats               its sound, one channel, as it's recorded
//   F                             the sound is over: say the take's text
//   X                             the take is given up
// stdout, one JSON object a line:
//   {"event":"status","state":"ready|missing|fetching|unfetched|language|unavailable|old|none",
//    "locale":"en-US"}            `language`: the recognizers don't know this one
//   {"event":"heard","id":7,"by":"writer|spotter","final":true,"text":"…",
//    "words":[["Open",0.12,0.40],…]}          words only with a final result
//   {"event":"done","id":7}
//   {"event":"failed","id":7,"message":"…"}

import AVFoundation
import Foundation
import Speech

// Came with the same SDK as SpeechAnalyzer; Speech itself is far older, so it can't tell.
#if canImport(FoundationModels)
  import FoundationModels
#endif

let outLock = NSLock()
func emit(_ dict: [String: Any]) {
  guard var data = try? JSONSerialization.data(withJSONObject: dict, options: [.sortedKeys])
  else { return }
  data.append(0x0A)
  outLock.lock()
  defer { outLock.unlock() }
  FileHandle.standardOutput.write(data)
}
func status(_ state: String, _ locale: String? = nil) {
  var line = ["event": "status", "state": state]
  line["locale"] = locale
  emit(line)
}

/// When the last frame came, and whether a take is open: quiet for `idleLimit` with none, the
/// helper ends, and the models' memory with it.
final class Quiet: @unchecked Sendable {
  private let lock = NSLock()
  private var at = Date()
  private var fetching = false
  /// A model starts to be fetched, one at a time: the helper stays until it's in.
  func fetch() -> Bool {
    lock.lock()
    defer { lock.unlock() }
    if fetching { return false }
    fetching = true
    return true
  }
  func fetched() {
    lock.lock()
    fetching = false
    at = Date()
    lock.unlock()
  }
  func now() {
    lock.lock()
    at = Date()
    lock.unlock()
  }
  func quietFor() -> TimeInterval {
    lock.lock()
    defer { lock.unlock() }
    return fetching ? 0 : Date().timeIntervalSince(at)
  }
}
let quiet = Quiet()
let idleLimit: TimeInterval = 180

#if canImport(FoundationModels)
  @available(macOS 26.0, *)
  enum Models {
    /// The transcriber's form of a language, and whether it's on this Mac.
    static func writer(_ locale: Locale) async -> (Locale, Bool)? {
      guard SpeechTranscriber.isAvailable,
        let own = await SpeechTranscriber.supportedLocale(equivalentTo: locale)
      else { return nil }
      let here = await SpeechTranscriber.installedLocales
      return (own, here.contains { $0.identifier(.bcp47) == own.identifier(.bcp47) })
    }

    /// The dictation recognizer's, only where it's on this Mac already: a take does without it.
    static func spotter(_ locale: Locale) async -> Locale? {
      guard let own = await DictationTranscriber.supportedLocale(equivalentTo: locale) else {
        return nil
      }
      let here = await DictationTranscriber.installedLocales
      return here.contains { $0.identifier(.bcp47) == own.identifier(.bcp47) } ? own : nil
    }

    static func makeWriter(_ locale: Locale) -> SpeechTranscriber {
      SpeechTranscriber(
        locale: locale, transcriptionOptions: [], reportingOptions: [],
        attributeOptions: [.audioTimeRange])
    }

    static func makeSpotter(_ locale: Locale) -> DictationTranscriber {
      DictationTranscriber(
        locale: locale, contentHints: [], transcriptionOptions: [],
        reportingOptions: [.volatileResults], attributeOptions: [.audioTimeRange])
    }

    static let options = SpeechAnalyzer.Options(
      priority: .userInitiated, modelRetention: .processLifetime)

    /// The recognizers don't know this language, or can't run here.
    static func unknown(_ name: String) {
      status(SpeechTranscriber.isAvailable ? "language" : "unavailable", name)
    }

    /// Have macOS fetch the model this language lacks: it does so from Apple, once for every
    /// app, and keeps it. Only for a take, so nothing is fetched before the mic is clicked.
    static func fetch(_ own: Locale, _ name: String) {
      guard quiet.fetch() else { return }
      status("fetching", name)
      Task {
        defer { quiet.fetched() }
        do {
          if let request = try await AssetInventory.assetInstallationRequest(
            supporting: [makeWriter(own)])
          {
            try await request.downloadAndInstall()
          }
        } catch {
          status("unfetched", name)
          return
        }
        await ready(name)
      }
    }

    /// Load the models, where they're on this Mac.
    static func ready(_ name: String) async {
      let locale = Locale(identifier: name)
      guard let (own, installed) = await writer(locale) else { return unknown(name) }
      guard installed else { return status("missing", name) }
      // Loaded now, so the first take doesn't wait for them.
      var modules: [any SpeechModule] = [makeWriter(own)]
      if let quick = await spotter(locale) { modules.append(makeSpotter(quick)) }
      if let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: modules) {
        let analyzer = SpeechAnalyzer(modules: modules, options: options)
        try? await analyzer.prepareToAnalyze(in: format)
        await analyzer.cancelAndFinishNow()
      }
      status("ready", name)
    }
  }

  /// One take: sound in as it comes (kept in order while the recognizers get ready, so nothing
  /// said meanwhile is lost), results out.
  @available(macOS 26.0, *)
  final class Take: @unchecked Sendable {
    let id: Int
    private let sound: AsyncStream<[Float]>.Continuation
    private var work: Task<Void, Never>?

    init(id: Int, locale: String, rate: Double, names: [String]) {
      self.id = id
      let (stream, sound) = AsyncStream<[Float]>.makeStream()
      self.sound = sound
      work = Task(priority: .userInitiated) {
        do {
          try await Take.run(id: id, locale: locale, rate: rate, names: names, sound: stream)
        } catch is CancellationError {
        } catch {
          if !Task.isCancelled {
            emit(["event": "failed", "id": id, "message": error.localizedDescription])
          }
        }
      }
    }

    func add(_ samples: [Float]) { sound.yield(samples) }
    func finish() { sound.finish() }
    func cancel() {
      work?.cancel()
      sound.finish()
    }

    private struct Unready: LocalizedError {
      var errorDescription: String? { "The speech model for this language isn't on this Mac yet." }
    }

    private static func run(
      id: Int, locale name: String, rate: Double, names: [String], sound: AsyncStream<[Float]>
    ) async throws {
      let locale = Locale(identifier: name)
      guard let (own, installed) = await Models.writer(locale) else {
        Models.unknown(name)
        throw Unready()
      }
      guard installed else {
        Models.fetch(own, name)
        throw Unready()
      }
      let writer = Models.makeWriter(own)
      var modules: [any SpeechModule] = [writer]
      var listeners = [
        Task {
          for try await r in writer.results {
            say(id, "writer", r.text, final: r.isFinal)
          }
        }
      ]
      if let quick = await Models.spotter(locale) {
        let spotter = Models.makeSpotter(quick)
        modules.append(spotter)
        listeners.append(
          Task {
            for try await r in spotter.results {
              say(id, "spotter", r.text, final: r.isFinal)
            }
          })
      }
      defer { listeners.forEach { $0.cancel() } }
      guard
        let given = AVAudioFormat(
          commonFormat: .pcmFormatFloat32, sampleRate: rate, channels: 1, interleaved: false),
        let wanted = await SpeechAnalyzer.bestAvailableAudioFormat(
          compatibleWith: modules, considering: given),
        let converter = AVAudioConverter(from: given, to: wanted)
      else { throw Unready() }
      let analyzer = SpeechAnalyzer(modules: modules, options: Models.options)
      if !names.isEmpty {
        let context = AnalysisContext()
        context.contextualStrings = [.general: names]
        try await analyzer.setContext(context)
      }
      let (input, feed) = AsyncStream<AnalyzerInput>.makeStream()
      try await analyzer.start(inputSequence: input)
      for await samples in sound {
        if Task.isCancelled { break }
        if let buffer = convert(samples, given, wanted, converter) {
          feed.yield(AnalyzerInput(buffer: buffer))
        }
      }
      feed.finish()
      if Task.isCancelled {
        await analyzer.cancelAndFinishNow()
        return
      }
      try await analyzer.finalizeAndFinishThroughEndOfInput()
      // Every result is in once a module's sequence ends.
      for l in listeners { try await l.value }
      if !Task.isCancelled { emit(["event": "done", "id": id]) }
    }

    private static func convert(
      _ samples: [Float], _ given: AVAudioFormat, _ wanted: AVAudioFormat,
      _ converter: AVAudioConverter
    ) -> AVAudioPCMBuffer? {
      let count = AVAudioFrameCount(samples.count)
      guard count > 0, let from = AVAudioPCMBuffer(pcmFormat: given, frameCapacity: count),
        let to = AVAudioPCMBuffer(
          pcmFormat: wanted,
          frameCapacity: AVAudioFrameCount(
            Double(count) * wanted.sampleRate / given.sampleRate) + 32)
      else { return nil }
      from.frameLength = count
      samples.withUnsafeBufferPointer {
        from.floatChannelData![0].update(from: $0.baseAddress!, count: samples.count)
      }
      var handed = false
      converter.convert(to: to, error: nil) { _, state in
        if handed {
          state.pointee = .noDataNow
          return nil
        }
        handed = true
        state.pointee = .haveData
        return from
      }
      return to.frameLength > 0 ? to : nil
    }

    private static func say(_ id: Int, _ by: String, _ text: AttributedString, final: Bool) {
      if Task.isCancelled { return }
      var line: [String: Any] = [
        "event": "heard", "id": id, "by": by, "final": final,
        "text": String(text.characters),
      ]
      if final {
        line["words"] = text.runs.compactMap { run -> [Any]? in
          guard let at = run.audioTimeRange else { return nil }
          let word = String(text[run.range].characters)
          // Hundredths: `JSONSerialization` writes a plain Double out in full.
          let t = { (s: Double) in (s * 100).rounded() / 100 }
          return [word, t(at.start.seconds), t(at.end.seconds)]
        }
      }
      emit(line)
    }
  }
#endif

func object(_ data: Data) -> [String: Any] {
  (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
}

func supported() -> String? {
  #if canImport(FoundationModels)
    if #available(macOS 26.0, *) {
      return SpeechTranscriber.isAvailable ? nil : "unavailable"
    }
    return "old"
  #else
    // Built against an SDK older than the recognizers: this helper can never run them.
    return "none"
  #endif
}

if CommandLine.arguments.contains("--probe") {
  status(supported() ?? "ready")
  exit(0)
}
if let why = supported() {
  status(why)
  exit(0)
}

func readExactly(_ n: Int) -> Data? {
  var data = Data(capacity: n)
  while data.count < n {
    var piece = [UInt8](repeating: 0, count: n - data.count)
    let got = read(0, &piece, piece.count)
    if got <= 0 { return nil }
    data.append(contentsOf: piece[0..<got])
  }
  return data
}

#if canImport(FoundationModels)
  @available(macOS 26.0, *)
  func serve() {
    var take: Take?
    while let head = readExactly(5) {
      let size = head[1...4].reversed().reduce(0) { $0 << 8 | Int($1) }
      guard size <= 1 << 24, let body = size == 0 ? Data() : readExactly(size) else { break }
      quiet.now()
      switch head[0] {
      case UInt8(ascii: "W"):
        let locale = object(body)["locale"] as? String ?? "en-US"
        Task { await Models.ready(locale) }
      case UInt8(ascii: "S"):
        take?.cancel()
        let o = object(body)
        take = Take(
          id: o["id"] as? Int ?? 0, locale: o["locale"] as? String ?? "en-US",
          rate: o["rate"] as? Double ?? 48000, names: o["names"] as? [String] ?? [])
      case UInt8(ascii: "A"):
        take?.add(
          body.withUnsafeBytes { raw in
            (0..<raw.count / 4).map { raw.loadUnaligned(fromByteOffset: $0 * 4, as: Float.self) }
          })
      case UInt8(ascii: "F"):
        take?.finish()
      case UInt8(ascii: "X"):
        take?.cancel()
        take = nil
      default:
        break
      }
    }
    // Trek closed the pipe, or is gone.
    exit(0)
  }

  if #available(macOS 26.0, *) {
    let reader = Thread { serve() }
    reader.stackSize = 1 << 20
    reader.qualityOfService = .userInteractive
    reader.start()
  }
#endif
let idleCheck = DispatchSource.makeTimerSource(queue: .global())
idleCheck.schedule(deadline: .now() + 30, repeating: 30)
idleCheck.setEventHandler {
  if quiet.quietFor() > idleLimit { exit(0) }
}
idleCheck.resume()
dispatchMain()
