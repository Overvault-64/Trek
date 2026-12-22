import Foundation

/// The demo's thread whose agent asks for a secret, under an invented name: the Mac puts up its
/// card, and so does this app. `-TrekDemoWithout secret_answer` plays a Mac from before a paired
/// device could give one, and the demo PC (`-TrekDemoPC YES`) is reached without encryption.
enum DemoSecret {
    static let thread = "t-weather"
    static let name = "SUMMIT_WEATHER_KEY"
    static let why = "To fetch tomorrow’s forecast for each hut on the trail map."
    /// What `t-profile`'s sub-agent asks for with `-TrekDemoSubAsk secret`.
    static let subName = "BENCH_UPLOAD_TOKEN"
    static let subWhy = "To add the results to the benchmark dashboard."

    static func ask(_ request: String, _ name: String, _ why: String) -> SecretAsk { SecretAsk(requestId: request, name: name, why: why) }

    /// The computer's own words for it, which name the computer it runs on.
    static func here(_ platform: String) -> String { platform == "windows" ? "this PC" : "this Mac" }
    static func waiting(_ name: String, _ platform: String) -> String { "Needs \(name). Enter it on \(here(platform))." }
    static func closed(_ name: String, _ platform: String) -> String { "Asked for \(name) on \(here(platform))." }
    static func saved(_ name: String) -> String { "\(name) saved for this session. The agent has its file's path, not the value." }
}
