// trek-predict: Apple's on-device model (Foundation Models, macOS 26 and later) for the
// composer's prediction. Nothing here opens a network connection: the model runs
// on this Mac, in the system's own process, and what it's asked never leaves it.
//
// It is compiled for the oldest macOS Trek runs on, against an SDK that knows the framework, so
// one helper serves every Mac: on an older macOS it starts, says `old` and answers nothing.
//
//   trek-predict            answer requests until stdin closes, or two minutes pass without one
//                           (Trek starts it again with the next request)
//   trek-predict --probe    print one status line and exit
// stdin, one JSON object a line:
//   {"id":7,"instructions":"…","prompt":"…","max_tokens":48}
//                           a prediction; the one before it is cancelled first
//   {"cancel":true}         cancel what's in flight
//   {"status":true}         say again whether the model can run
// stdout, one JSON object a line:
//   {"event":"status","state":"ready|off|downloading|ineligible|unavailable|old|none"}
//   {"event":"text","id":7,"text":"…"}
//   {"event":"error","id":7,"kind":"cancelled|refused|busy|window|language|other","message":"…"}

import Foundation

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

/// Whether the model can run here, as one word.
func state() -> String {
  #if canImport(FoundationModels)
    if #available(macOS 26.0, *) {
      switch SystemLanguageModel.default.availability {
      case .available: return "ready"
      case .unavailable(.appleIntelligenceNotEnabled): return "off"
      case .unavailable(.modelNotReady): return "downloading"
      case .unavailable(.deviceNotEligible): return "ineligible"
      default: return "unavailable"
      }
    }
    return "old"
  #else
    // Built against an SDK older than the framework: this helper can never run the model.
    return "none"
  #endif
}

func status() {
  emit(["event": "status", "state": state()])
}

if CommandLine.arguments.contains("--probe") {
  status()
  exit(0)
}

/// What went wrong, by the error's case name: the framework's error type changed between macOS 26
/// and 27 (`LanguageModelSession.GenerationError`, then `LanguageModelError`), and an older SDK
/// lacks cases a newer one has, so no case is named in code.
func kind(_ error: Error) -> String {
  let name = (Mirror(reflecting: error).children.first?.label ?? String(describing: error))
    .lowercased()
  if name.contains("guardrail") || name.contains("refusal") { return "refused" }
  if name.contains("ratelimit") || name.contains("concurrent") || name.contains("timeout") {
    return "busy"
  }
  if name.contains("context") { return "window" }
  if name.contains("language") { return "language" }
  return "other"
}

#if canImport(FoundationModels)
  @available(macOS 26.0, *)
  func predict(id: Int, instructions: String, prompt: String, maxTokens: Int) async {
    do {
      // A session of its own each time: a prediction must not read the one before it.
      let session = LanguageModelSession(instructions: instructions)
      // Set as properties: the initializer's labels differ between the macOS 26 and 27 SDKs.
      // Its likeliest answer, the same each time for the same text: a word's end is kept only
      // when it's right, and no sample is likelier to be.
      var options = GenerationOptions()
      options.sampling = .greedy
      options.maximumResponseTokens = maxTokens
      let response = try await session.respond(to: prompt, options: options)
      if Task.isCancelled {
        emit(["event": "error", "id": id, "kind": "cancelled", "message": ""])
      } else {
        emit(["event": "text", "id": id, "text": response.content])
      }
    } catch is CancellationError {
      emit(["event": "error", "id": id, "kind": "cancelled", "message": ""])
    } catch {
      emit([
        "event": "error", "id": id, "kind": kind(error), "message": error.localizedDescription,
      ])
    }
  }
#endif

/// The prediction in flight, to cancel when the next line asks for another.
final class InFlight: @unchecked Sendable {
  private let lock = NSLock()
  private var task: Task<Void, Never>?
  func replace(_ next: Task<Void, Never>?) {
    lock.lock()
    let old = task
    task = next
    lock.unlock()
    old?.cancel()
  }
}
let inFlight = InFlight()

/// When Trek last asked for anything. Quiet for `idleLimit`, the helper ends rather than sit
/// beside a Trek nobody is typing in; a prediction never takes that long, so none is in flight.
final class LastAsked: @unchecked Sendable {
  private let lock = NSLock()
  private var at = Date()
  func now() {
    lock.lock()
    at = Date()
    lock.unlock()
  }
  func quietFor() -> TimeInterval {
    lock.lock()
    defer { lock.unlock() }
    return Date().timeIntervalSince(at)
  }
}
let lastAsked = LastAsked()
let idleLimit: TimeInterval = 120

func handle(_ line: String) {
  lastAsked.now()
  guard let data = line.data(using: .utf8),
    let v = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
  else { return }
  if v["status"] != nil {
    status()
    return
  }
  if v["cancel"] != nil {
    inFlight.replace(nil)
    return
  }
  guard let id = v["id"] as? Int else { return }
  let instructions = v["instructions"] as? String ?? ""
  let prompt = v["prompt"] as? String ?? ""
  let maxTokens = max(1, min(v["max_tokens"] as? Int ?? 48, 256))
  #if canImport(FoundationModels)
    if #available(macOS 26.0, *), state() == "ready" {
      inFlight.replace(
        Task {
          await predict(id: id, instructions: instructions, prompt: prompt, maxTokens: maxTokens)
        })
      return
    }
  #endif
  emit(["event": "error", "id": id, "kind": "other", "message": state()])
}

status()
let reader = Thread {
  while let line = readLine(strippingNewline: true) {
    handle(line)
  }
  // Trek closed the pipe, or is gone.
  exit(0)
}
reader.stackSize = 1 << 20
reader.start()
let idleCheck = DispatchSource.makeTimerSource(queue: .global())
idleCheck.schedule(deadline: .now() + 30, repeating: 30)
idleCheck.setEventHandler {
  if lastAsked.quietFor() > idleLimit { exit(0) }
}
idleCheck.resume()
dispatchMain()
