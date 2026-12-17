import Foundation

/// The demo's thread where a connection asks before it does something, with invented people and
/// places. `-TrekDemoServerAsk always` has the choices that are kept at the server, `form` a
/// general form, `off` a Mac that takes no "always" from a phone.
enum DemoServerAsk {
    static let thread = "t-huts"

    static var ask: ServerAsk {
        let kind = UserDefaults.standard.string(forKey: "TrekDemoServerAsk")
        var ask = ServerAsk(requestId: "trek-server-ask-1", lasting: kind != "off")
        switch kind {
        case "form":
            ask.form = ServerForm(from: "Hut bookings", tool: "book_bunks", label: "book bunks", message: "Two nights at Glacier Hut, 18 to 20 July.", fields: [
                ServerField(key: "contact", title: "Contact", required: true, kind: .text, format: "email"),
                ServerField(key: "bunks", title: "Bunks", kind: .number, whole: true, default: .whole(2)),
                ServerField(key: "room", title: "Room", required: true, kind: .choice,
                            choices: [ServerChoice(value: "attic", title: "The attic"), ServerChoice(value: "hall", title: "The hall")]),
                ServerField(key: "quiet", title: "Quiet hours", kind: .yesNo, default: .yes(true)),
            ])
        default:
            let kept = kind == nil ? [] : [
                ServerChoice(value: "ALLOW_AUDIENCE_ALWAYS", title: "Always allow for these recipients", lasting: true),
                ServerChoice(value: "ALLOW_TOOL_ALWAYS", title: "Always allow this tool", lasting: true),
            ]
            ask.form = ServerForm(from: "Gmail", account: "maya@example.com", tool: "send_message", label: "send message",
                                  message: "To: huts@example.com\nSubject: Two bunks, 18 to 20 July\n\nHello, could we have two bunks at Glacier Hut for the nights of 18 and 19 July? We arrive around 4 pm.\n\nMaya",
                                  fields: [ServerField(key: "approval_choice", title: "Allow Trek to send this message?", required: true, kind: .choice,
                                                       choices: [ServerChoice(value: "ALLOW_ONCE", title: "Allow once")] + kept
                                                           + [ServerChoice(value: "DENY_ONCE", title: "Don’t allow", no: true)])])
        }
        return ask
    }

    static func waiting(_ platform: String) -> String { "\(ask.form.title). Answer it on \(DemoSecret.here(platform))." }
    static func closed(_ platform: String) -> String { "\(ask.form.from) asked before “\(ask.form.label)” on \(DemoSecret.here(platform))." }
    static func said(_ what: String) -> String { "\(ask.form.from) asked before “\(ask.form.label)”: \(what)" }
}
