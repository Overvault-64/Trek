import SwiftUI
import UIKit

// What Bots and Connections draw with: a listed server's logo (the one the Mac draws, from the
// Mac), a bot's picture, how each stands in Trek's status colours, and the field a key is typed
// in.

/// A listed server's logo on its tile, as the Mac's catalog draws it; its first letter on a quiet
/// tile when Trek has no logo of it.
struct IntegrationLogo: View {
    var hash: String?
    var entry: String?
    var name: String
    var link: HostLink
    var size: CGFloat = 30
    @Environment(AppModel.self) private var model
    @State private var loaded: IconStore.Icon?

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.24, style: .continuous)
        ZStack {
            if let image = (loaded ?? hash.flatMap { IconStore.shared.cached($0) })?.image {
                Image(uiImage: image).resizable().interpolation(.high).scaledToFit()
            } else {
                Text(String(name.prefix(1)).uppercased())
                    .font(.system(size: size * 0.45, weight: .semibold))
                    .foregroundStyle(Trek.muted)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Trek.foreground.opacity(0.06))
            }
        }
        .frame(width: size, height: size)
        .clipShape(shape)
        .overlay(shape.strokeBorder(Trek.foreground.opacity(0.08), lineWidth: 1))
        .accessibilityHidden(true)
        .task(id: hash) {
            guard let hash, let entry else { return }
            loaded = await IconStore.shared.icon(hash, ask: model.integrationIcon(integration: entry, on: link))
        }
    }
}

/// A bot's picture, round: one of Trek's characters or the picture it was given.
struct BotAvatar: View {
    var hash: String?
    /// The bot it's of, or the character's number.
    var bot: String? = nil
    var pal: Int? = nil
    /// Its name, whose first letter stands in while there's no picture.
    var name: String = ""
    var link: HostLink
    var size: CGFloat = 34
    @Environment(AppModel.self) private var model
    @State private var loaded: IconStore.Icon?

    var body: some View {
        ZStack {
            Circle().fill(Trek.foreground.opacity(0.06))
            if let image = (loaded ?? hash.flatMap { IconStore.shared.cached($0) })?.image {
                Image(uiImage: image).resizable().interpolation(.high).scaledToFit()
                    .padding(pal != nil || bot != nil ? size * 0.06 : 0)
            } else if !name.isEmpty {
                Text(String(name.prefix(1)).uppercased())
                    .font(.system(size: size * 0.42, weight: .semibold))
                    .foregroundStyle(Trek.muted)
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
        .accessibilityHidden(true)
        .task(id: hash) {
            guard let hash else { return }
            loaded = await IconStore.shared.icon(hash, ask: model.integrationIcon(bot: bot, pal: pal, on: link))
        }
    }
}

extension BotState {
    /// Its words' colour: green when it's fine, blue at work, ember when it waits on you, red when
    /// something's wrong, quiet when paused.
    var tint: Color {
        switch self {
        case .connected: Trek.done
        case .working: Trek.working
        case .needsYou, .needsKey, .signedOut: Trek.needsYou
        case .error: Trek.failed
        case .paused, .unknown: Trek.muted
        }
    }
}

extension ServerState {
    var tint: Color {
        switch self {
        case .connected: Trek.done
        case .signingIn, .needsSignIn, .needsKey: Trek.needsYou
        case .error: Trek.failed
        case .off, .checking, .unknown: Trek.muted
        }
    }

    /// Something is under way: the page asks again shortly.
    var moving: Bool { self == .checking || self == .signingIn }
}

/// A row's state line: a dot in the state's colour and the Mac's words.
struct StateLine: View {
    var words: String
    var tint: Color

    var body: some View {
        HStack(spacing: 6) {
            Circle().fill(tint).frame(width: 7, height: 7)
            Text(words)
                .font(.ui(.footnote))
                .foregroundStyle(tint == Trek.muted ? Trek.muted : Trek.foreground)
                .lineLimit(2)
        }
        .accessibilityElement(children: .combine)
    }
}

/// A field for a key, a token or a client's secret: dots, no autocorrection or suggestions, and
/// kept out of screenshots iOS takes for the app switcher.
struct SecretField: View {
    var label: String
    @Binding var text: String

    var body: some View {
        SecureField(label, text: $text)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .textContentType(.none)
            .privacySensitive()
    }
}

extension HostLink {
    /// A key typed here may go to this machine: over an encrypted link (or to the demo Mac, which
    /// is on this phone).
    var takesSecrets: Bool { transport.isEncrypted || id == "demo" }

    /// Said under a field whose key goes to this machine.
    var secretsLine: String {
        takesSecrets
            ? "Sent to \(name) over the encrypted link and kept in its keychain. This \(ThisDevice.noun) keeps none of it."
            : "The link to \(name) isn't encrypted, so a key can't go over it. Pair again to encrypt it."
    }
}

/// Under a key's field on a link that isn't encrypted: the way to one that is. Its own sheet,
/// since the page it's on may itself be in one.
struct PairAgainRow: View {
    var link: HostLink
    @Environment(AppModel.self) private var model
    @State private var scanning = false

    var body: some View {
        if !link.takesSecrets {
            Button("Pair again…") { scanning = true }
                .sheet(isPresented: $scanning) {
                    ScannerSheet(again: link) { found in
                        scanning = false
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { model.offer(found) }
                    }
                }
        }
    }
}

/// Bots and Connections for `link`, as Settings rows, where its Mac serves them (an older Mac
/// doesn't list them and the rows aren't there). `onMachine`: under the machine's own name.
struct IntegrationRows: View {
    var link: HostLink
    var onMachine = false

    var body: some View {
        if link.serves(.bots) {
            NavigationLink {
                BotsView(link: link)
            } label: {
                SettingsLabel(title: onMachine ? "Bots on \(MachineTag.short(link.name))" : "Bots",
                              subtitle: IntegrationKind.bots.summary, symbol: IntegrationKind.bots.symbol)
            }
        }
        if link.serves(.connections) {
            NavigationLink {
                ConnectionsView(link: link)
            } label: {
                SettingsLabel(title: onMachine ? "Connections on \(MachineTag.short(link.name))" : "Connections",
                              subtitle: "Google Workspace, Microsoft 365, GitHub and more", symbol: "point.3.connected.trianglepath.dotted")
            }
        }
    }
}
