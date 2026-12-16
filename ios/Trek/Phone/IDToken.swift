import Foundation
import Security

/// An OpenID Connect ID token, read only after its signature was checked against the issuer's
/// published keys (RS256, the one algorithm OpenAI's discovery document names).
nonisolated struct IDToken: Equatable, Sendable {
    var subject: String
    var email: String?
    var name: String?

    /// How far this device's clock may be off.
    static let leeway: TimeInterval = 60

    struct Refused: Error, Equatable { var why: String; init(_ why: String) { self.why = why } }

    /// Checks `token` whole: signature, issuer, audience, expiry, nonce and a subject.
    static func verify(_ token: String, keys: Data, issuer: String, audience: String, nonce: String, now: Date = Date()) throws -> IDToken {
        let parts = token.split(separator: ".", omittingEmptySubsequences: false).map(String.init)
        guard parts.count == 3,
              let header = object(parts[0]), let claims = object(parts[1]), let signature = data(parts[2]) else { throw Refused("not a token") }
        guard header["alg"] as? String == "RS256" else { throw Refused("algorithm") }
        let list = ((try? JSONSerialization.jsonObject(with: keys)) as? [String: Any])?["keys"] as? [[String: Any]] ?? []
        let kid = header["kid"] as? String
        // The key the token names; without a name, any of the issuer's RSA keys.
        let candidates = list.filter { $0["kty"] as? String == "RSA" && (kid == nil || $0["kid"] as? String == kid) }
        let signed = Data("\(parts[0]).\(parts[1])".utf8)
        guard candidates.contains(where: { key in
            guard let n = (key["n"] as? String).flatMap(data), let e = (key["e"] as? String).flatMap(data), let k = publicKey(n: n, e: e) else { return false }
            return SecKeyVerifySignature(k, .rsaSignatureMessagePKCS1v15SHA256, signed as CFData, signature as CFData, nil)
        }) else { throw Refused(candidates.isEmpty ? "unknown key" : "signature") }

        guard claims["iss"] as? String == issuer else { throw Refused("issuer") }
        let audiences = (claims["aud"] as? [String]) ?? (claims["aud"] as? String).map { [$0] } ?? []
        guard audiences.contains(audience) else { throw Refused("audience") }
        // Several audiences: the token names the one it was made for.
        if audiences.count > 1 || claims["azp"] != nil, claims["azp"] as? String != audience { throw Refused("audience") }
        guard let exp = (claims["exp"] as? NSNumber)?.doubleValue, exp + leeway > now.timeIntervalSince1970 else { throw Refused("expired") }
        if let iat = (claims["iat"] as? NSNumber)?.doubleValue, iat - leeway > now.timeIntervalSince1970 { throw Refused("not yet valid") }
        guard claims["nonce"] as? String == nonce else { throw Refused("nonce") }
        guard let sub = claims["sub"] as? String, !sub.isEmpty else { throw Refused("subject") }
        return IDToken(subject: sub, email: claims["email"] as? String, name: claims["name"] as? String)
    }

    private static func object(_ part: String) -> [String: Any]? {
        data(part).flatMap { (try? JSONSerialization.jsonObject(with: $0)) as? [String: Any] }
    }

    /// base64url, padded or not.
    static func data(_ s: String) -> Data? {
        var t = s.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        while t.count % 4 != 0 { t += "=" }
        return Data(base64Encoded: t)
    }

    /// An RSA public key from its modulus and exponent (PKCS#1, which `SecKey` reads).
    private static func publicKey(n: Data, e: Data) -> SecKey? {
        func der(_ tag: UInt8, _ body: Data) -> Data {
            var out = Data([tag])
            if body.count < 128 {
                out.append(UInt8(body.count))
            } else {
                var size = body.count
                var bytes: [UInt8] = []
                while size > 0 { bytes.insert(UInt8(size & 0xff), at: 0); size >>= 8 }
                out.append(0x80 | UInt8(bytes.count))
                out.append(contentsOf: bytes)
            }
            return out + body
        }
        func integer(_ d: Data) -> Data {
            let trimmed = Data(d.drop { $0 == 0 })
            return der(0x02, (trimmed.first ?? 0) & 0x80 != 0 ? Data([0]) + trimmed : trimmed)
        }
        // 2048 bits at least: anything shorter isn't a key to trust.
        guard n.count >= 256 else { return nil }
        let key = der(0x30, integer(n) + integer(e))
        return SecKeyCreateWithData(key as CFData, [
            kSecAttrKeyType as String: kSecAttrKeyTypeRSA,
            kSecAttrKeyClass as String: kSecAttrKeyClassPublic,
        ] as CFDictionary, nil)
    }
}
