//! Secret references: an agent names where a secret lives (`op://Dev/Stripe/test-key`,
//! `keychain://GITHUB_TOKEN`) and Trek fetches it when it's used, after the user's yes on the
//! thread's card (docs/connections-secrets-payments.md, Phase 1).
//!
//! The value never goes back to the agent. Trek runs the command itself with the value in that
//! process's environment (`run`), or writes it to a private file that goes when the turn ends
//! (`session_secrets::save_for_turn`). Every value Trek fetches is registered for scrubbing, in
//! the forms a command is likely to print it in (`remember_value`).
//!
//! - [`reference`]: the reference syntax of each provider, and the patterns grants use.
//! - [`providers`]: Trek's own Keychain store, 1Password (`op`), Bitwarden (`bw`), and the
//!   services with a module each, Bitwarden Secrets Manager ([`bws`]), [`doppler`] and
//!   [`infisical`]: where each stands, and fetching a value.
//! - [`tools`]: the CLIs Trek downloads itself, pinned.
//! - [`grants`]: the user's yes ahead of time, for one project; "always" ones sealed with a key
//!   in the Keychain, so a grant an agent writes into the settings file counts for nothing.
//! - [`hosts`]: which hosts a command reaches, for grants that name them.
//! - [`run`]: running a command with secrets in its environment, its output scrubbed.
//! - [`audit`]: every request and answer, one JSON line each, chained by SHA-256.

pub mod audit;
pub mod bws;
pub mod doppler;
pub mod grants;
pub mod hosts;
pub mod infisical;
pub mod providers;
pub mod reference;
pub mod run;
pub mod tools;

pub use reference::{Provider, Reference};

use base64::Engine as _;

/// How a secret reaches what uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Trek runs the agent's command with the value in its environment (`run_with_secrets`).
    Run,
    /// A private file the agent is given the path of, gone when the turn ends (`use_secret`).
    File,
    /// Trek fills it into a field of the page in its Browser (`browser_fill_secret`).
    Fill,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::Run => "run",
            Mode::File => "file",
            Mode::Fill => "fill",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Run => "Trek runs the command",
            Mode::File => "A file for this turn",
            Mode::Fill => "Trek fills the page",
        }
    }
}

/// The shortest value whose pieces of base64 and hex Trek also looks for: a shorter one's would
/// take ordinary text out.
const MIN_PIECES: usize = 8;

/// The forms a command is likely to print `value` in: as it is; base64 (standard and URL-safe,
/// with and without padding), alone and inside a larger blob (HTTP Basic auth's `user:token`);
/// hex, lower and upper case (`xxd -p`); percent-encoded, JSON-escaped and shell-quoted. Each one
/// Trek takes out of what it shows or keeps.
pub fn encodings(value: &str) -> Vec<String> {
    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
    let mut out = vec![value.to_string()];
    let b = value.as_bytes();
    let engines = [
        STANDARD.encode(b),
        STANDARD_NO_PAD.encode(b),
        URL_SAFE.encode(b),
        URL_SAFE_NO_PAD.encode(b),
    ];
    out.extend(engines);
    if b.len() >= MIN_PIECES {
        // Inside a blob the value starts 0, 1 or 2 bytes into a group of three, and each start
        // encodes it differently. For each, the characters made of its bytes alone: not the first
        // ones (part filler) nor a last one that the bytes after it share.
        for filler in 0..3 {
            let mut bytes = vec![0u8; filler];
            bytes.extend_from_slice(b);
            let (start, end) = ((filler * 8).div_ceil(6), bytes.len() * 8 / 6);
            for engine in [STANDARD_NO_PAD, URL_SAFE_NO_PAD] {
                out.push(engine.encode(&bytes)[start..end].to_string());
            }
        }
        out.push(hex::encode(b));
        out.push(hex::encode_upper(b));
    }
    // As a URL or a form's body carries it, which depends on who wrote it: by RFC 3986, by
    // `encodeURIComponent`, by a form (`+` for a space), and what a browser leaves of one put in an
    // address as it is (its query, its path, its user name and password).
    for (kept, plus) in [
        ("-_.~", false),
        ("-_.!~*'()", false),
        ("*-._", true),
        ("!$%&()*+,-./:;=?@[\\]^_`{|}~", false),
        ("!$%&'()*+,-./:;=?@[\\]^_`{|}~", false),
        ("!$%&'()*+,-./:;=@[\\]^_|~", false),
        ("!$%&'()*+,-.~_", false),
    ] {
        let encoded = percent_encode(value, kept, plus);
        out.push(lower_escapes(&encoded));
        out.push(encoded);
    }
    if let Ok(json) = serde_json::to_string(value) {
        out.push(json.trim_matches('"').to_string());
    }
    out.push(value.replace('\'', "'\\''"));
    let mut seen = std::collections::HashSet::new();
    out.retain(|v| !v.is_empty() && seen.insert(v.clone()));
    out
}

/// `text`'s `%XX` escapes in lower case.
fn lower_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut escape = 0;
    for c in text.chars() {
        if escape > 0 {
            escape -= 1;
            out.push(c.to_ascii_lowercase());
            continue;
        }
        if c == '%' {
            escape = 2;
        }
        out.push(c);
    }
    out
}

/// Every byte outside letters, digits and `kept` as `%XX` (a space as `+`, with `plus`).
pub(crate) fn percent_encode(value: &str, kept: &str, plus: bool) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b.is_ascii() && kept.contains(b as char) {
            out.push(b as char);
        } else if plus && b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `value` (fetched for `name`) and its other forms, registered so that transcripts, logs, crash
/// reports and anything a paired device is sent have it taken out (`session_secrets::scrub`).
pub fn remember_value(name: &str, value: &str) {
    for form in encodings(value) {
        crate::session_secrets::remember(name, &form);
    }
}

/// Whether `value` is too short to take out of text by its value alone (a PIN, mostly).
pub fn too_short_to_scrub(value: &str) -> bool {
    value.len() < crate::session_secrets::MIN_SCRUBBED
}

/// What a kept sign-in is known by, without keeping it: whose, and where it's for.
fn fingerprint(parts: &[&str]) -> String {
    use sha2::Digest as _;
    let mut hasher = sha2::Sha256::new();
    for part in parts {
        hasher.update(part.len().to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_known_in_the_forms_commands_print_it() {
        let forms = encodings("a+b/c?d=é'x");
        assert!(forms.contains(&"a+b/c?d=é'x".to_string()));
        assert!(forms.contains(&"YStiL2M/ZD3DqSd4".to_string()), "{forms:?}");
        assert!(
            forms.contains(&"YStiL2M_ZD3DqSd4".to_string()),
            "url-safe: {forms:?}"
        );
        assert!(
            forms.contains(&"a%2Bb%2Fc%3Fd%3D%C3%A9%27x".to_string()),
            "{forms:?}"
        );
        assert!(forms.contains(&"a+b/c?d=é'\\''x".to_string()), "{forms:?}");
        // The ways a browser writes one into an address.
        let forms = encodings("a b*c~d!e'f");
        for form in [
            "a%20b%2Ac~d%21e%27f",
            "a%20b*c~d!e'f",
            "a+b*c%7Ed%21e%27f",
            "a+b*c%7ed%21e%27f",
            "a%20b*c~d!e%27f",
        ] {
            assert!(forms.contains(&form.to_string()), "{form}: {forms:?}");
        }
        let plain = encodings("token123");
        assert_eq!(
            plain.iter().filter(|f| f.as_str() == "token123").count(),
            1,
            "each form once: {plain:?}"
        );
    }

    #[test]
    fn every_form_of_a_value_comes_out_of_text() {
        let value = "Zq9-unit-test-value-7";
        let known: Vec<(String, String)> = encodings(value)
            .into_iter()
            .map(|f| ("UNIT_VALUE".to_string(), f))
            .collect();
        let b64 = base64::engine::general_purpose::STANDARD.encode(value);
        let text = format!("raw {value} and b64 {b64}");
        let clean = crate::session_secrets::scrub(&text, &known);
        assert!(!clean.contains(value) && !clean.contains(&b64), "{clean}");
    }

    #[test]
    fn a_value_inside_a_larger_blob_comes_out_too() {
        use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
        let value = "Zq9-unit-test-value-7xY";
        let known: Vec<(String, String)> = encodings(value)
            .into_iter()
            .map(|f| ("UNIT_VALUE".to_string(), f))
            .collect();
        // HTTP Basic auth (`curl -v -u bob:$K`, `-u $K:`), at each alignment.
        for (before, after) in [
            ("bob:", ""),
            ("api:", ""),
            ("a:", ""),
            ("alice:", ""),
            ("", ":"),
            ("x", "\n"),
        ] {
            let blob = format!("{before}{value}{after}");
            for encoded in [STANDARD.encode(&blob), URL_SAFE_NO_PAD.encode(&blob)] {
                let text = format!("> Authorization: Basic {encoded}\r\n");
                let clean = crate::session_secrets::scrub(&text, &known);
                assert!(!clean.contains(&encoded), "{before:?}+{after:?}: {clean}");
            }
        }
        // `xxd -p`, `od`, `hexdump`.
        for hex in [hex::encode(value), hex::encode_upper(value)] {
            let clean = crate::session_secrets::scrub(&hex, &known);
            assert!(!clean.contains(&hex), "{clean}");
        }
        // A short value keeps to its own forms: its pieces would take ordinary text out.
        assert!(
            encodings("abc12").iter().all(|f| f.len() >= 5),
            "{:?}",
            encodings("abc12")
        );
    }
}
