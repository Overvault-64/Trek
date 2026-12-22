//! The platform's own names for the things Trek mentions: the file manager, the taskbar or Dock,
//! the credential store, "this Mac", "this PC" or "this computer". Every visible string that names
//! one of them reads from here, or from a `trek-i18n` message that picks by `os()`, so a Windows
//! window never says Finder, a Mac never says File Explorer, and Linux says neither.
//!
//! Fields are named for what they mean, not for the macOS word. A sentence that needs more than
//! a word swapped is held whole. The macOS table is today's wording, character for character.

/// One platform's wording. `words()` is the running platform's; `for_platform` is for tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Words {
    /// The file manager: "Finder", "File Explorer".
    pub file_manager: &'static str,
    pub show_in_file_manager: &'static str,

    /// The system's own package manager, one of the places an agent CLI may have come from.
    pub package_manager: &'static str,

    /// Where Trek keeps API keys and locked values, as the end of "kept in ...": "your Keychain".
    pub your_credential_store: &'static str,
    /// What the system checks before a purchase is approved, as "Approve with ...": "Touch ID".
    pub presence_check: &'static str,

    /// The computer Trek runs on: "this Mac", "this PC", and the same with "the" and bare.
    pub this_computer: &'static str,
    pub the_computer: &'static str,
    pub computer: &'static str,

    /// General › System, where closing the window would end Trek (no Dock keeps it up): the row
    /// that keeps it running in the tray instead, as (label, note). `None` where it stays anyway.
    pub stay_in_tray: Option<(&'static str, &'static str)>,

    pub screen_recording: Option<(&'static str, &'static str)>,
    /// Settings › Snapshots, where Snipping Tool decides what is captured: the one sentence that
    /// stands in for the mode, Hide Trek, shadow, sound and format rows. `None` where Trek asks
    /// for them.
    pub snipping_tool_note: Option<&'static str>,

    /// Settings › Tools › Computer use, where the system asks for no permission: the one sentence
    /// that stands in for the Accessibility and Screen Recording rows. `None` where it asks.
    pub computer_use_note: Option<&'static str>,

    /// The place a removed file goes to be got back from, as it ends "to the ...": "Trash".
    pub trash: &'static str,

    /// The system's own dictation, for where Trek's can't work (a Windows PC whose processor
    /// can't run Trek's): a dimmed mic's tip, and the end of the sentence that says why. `None`
    /// where Trek's always can (a Mac build that can't ask hides the mic instead).
    pub dictate_fallback: Option<&'static str>,

    /// The Browser tool when the system's web view can't be made (WebView2 on Windows).
    pub browser_unavailable: &'static str,

    /// The command that ends the app, as the platform's own apps name it (the command palette's).
    pub quit_app: &'static str,

    /// Settings › Notifications, when the system has Trek's banners turned off: where they're
    /// turned back on.
    pub banners_off_note: &'static str,
}

const MACOS: Words = Words {
    file_manager: "Finder",
    show_in_file_manager: "Show in Finder",

    package_manager: "Homebrew",

    your_credential_store: "your Keychain",
    presence_check: "Touch ID",

    this_computer: "this Mac",
    the_computer: "the Mac",
    computer: "Mac",

    stay_in_tray: None,

    screen_recording: Some((
        "Screen Recording",
        "macOS asks once; snapshots of other apps need it.",
    )),
    snipping_tool_note: None,

    computer_use_note: None,

    trash: "Trash",

    dictate_fallback: None,

    browser_unavailable: "The embedded browser isn't available on this system.",

    quit_app: "Quit Trek",

    banners_off_note: "macOS has Trek's banners turned off, so none show; sounds still play. Turn them on in System Settings › Notifications.",
};

const WINDOWS: Words = Words {
    file_manager: "File Explorer",
    show_in_file_manager: "Show in File Explorer",

    package_manager: "WinGet",

    your_credential_store: "Windows Credential Manager",
    presence_check: "Windows Hello",

    this_computer: "this PC",
    the_computer: "the PC",
    computer: "PC",

    stay_in_tray: Some((
        "Keep Trek in the tray when its window closes",
        "Agents keep working and banners still come. The tray icon, or opening Trek, brings the window back. Off, closing quits once nothing is at work.",
    )),

    screen_recording: None,
    snipping_tool_note: Some(
        "Snipping Tool decides whether a snapshot takes a window, an area or the screen, and Trek saves it as a PNG. Windows asks for no permission to capture the screen.",
    ),

    computer_use_note: Some(
        "Windows asks for no permission: once computer use is on, agents can see the screen, read apps' controls, click and type. They can't reach apps running as administrator.",
    ),

    trash: "Recycle Bin",

    dictate_fallback: Some("Press Win+H to dictate"),

    browser_unavailable: "The embedded browser needs Microsoft Edge WebView2, which couldn't be started on this PC.",

    quit_app: "Exit Trek",

    banners_off_note: "Windows has Trek's notifications turned off, so no banners show; sounds still play. Turn them on in Settings › System › Notifications.",
};

// Linux: the desktop varies (GNOME, KDE, Xfce...), so the words are the ones every desktop
// shares: the file manager, the keyring, the tray. No Dock badge, no Preview, no Win+H.
const LINUX: Words = Words {
    file_manager: "File Manager",
    show_in_file_manager: "Show in File Manager",

    package_manager: "your package manager",

    your_credential_store: "your keyring",
    presence_check: "your password",

    this_computer: "this computer",
    the_computer: "the computer",
    computer: "Computer",

    stay_in_tray: Some((
        "Keep Trek in the tray when its window closes",
        "Agents keep working and banners still come. The tray icon, or opening Trek, brings the window back. Off, or with no tray on the desktop, closing quits once nothing is at work.",
    )),

    screen_recording: None,
    snipping_tool_note: None,

    computer_use_note: Some(
        "Linux asks for no permission: once computer use is on, agents can see the screen, read apps' controls, click and type. It works on X11 sessions.",
    ),

    trash: "Trash can",

    dictate_fallback: None,

    browser_unavailable: "The embedded browser needs WebKitGTK and an X11 display (Xwayland in a Wayland session), which Trek couldn't start here.",

    quit_app: "Quit Trek",

    banners_off_note: "Your desktop has Trek's notifications turned off or no notification service runs, so no banners show; sounds still play. Turn them on in your desktop's notification settings.",
};

/// The platforms whose words differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    /// The platform this was built for.
    pub const fn here() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "linux") {
            Os::Linux
        } else {
            Os::Mac
        }
    }
}

/// The wording for a platform: Windows, or macOS.
pub const fn for_platform(windows: bool) -> Words {
    if windows { WINDOWS } else { MACOS }
}

/// The wording for `os`.
pub const fn for_os(os: Os) -> Words {
    match os {
        Os::Mac => MACOS,
        Os::Windows => WINDOWS,
        Os::Linux => LINUX,
    }
}

static MAC: Words = for_os(Os::Mac);
static WIN: Words = for_os(Os::Windows);
static LIN: Words = for_os(Os::Linux);

/// The platform whose wording `words()` gives: this one, or the one a test pretends to be on.
pub fn os() -> Os {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(os) = PRETEND.with(std::cell::Cell::get) {
        return os;
    }
    Os::here()
}

/// The wording of the platform running.
pub fn words() -> &'static Words {
    match os() {
        Os::Mac => &MAC,
        Os::Windows => &WIN,
        Os::Linux => &LIN,
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    /// The platform a test is pretending to be on, so one run sees every table (each GPUI test
    /// runs on its own thread).
    static PRETEND: std::cell::Cell<Option<Os>> = const { std::cell::Cell::new(None) };
}

/// Whether the platform whose words `words()` gives is Windows: for what a Mac has and Windows
/// hasn't (the iOS Simulator), which the table can't hold as a word.
pub fn is_windows() -> bool {
    os() == Os::Windows
}

/// Whether it's Linux: for what neither Apple's tools nor Windows' reach there (the iPhone tool,
/// computer use).
pub fn is_linux() -> bool {
    os() == Os::Linux
}

/// Whether it's a Mac: for what only Apple's tools do (the iOS Simulator, Xcode).
pub fn is_mac() -> bool {
    os() == Os::Mac
}

/// Until the guard drops, `words()` answers for Windows (`true`) or the Mac (`false`).
#[cfg(any(test, feature = "test-support"))]
pub fn pretend(windows: bool) -> impl Drop {
    pretend_os(if windows { Os::Windows } else { Os::Mac })
}

/// Until the guard drops, `words()` answers for `os`.
#[cfg(any(test, feature = "test-support"))]
pub fn pretend_os(os: Os) -> impl Drop {
    struct Restore(Option<Os>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRETEND.with(|p| p.set(self.0));
        }
    }
    Restore(PRETEND.with(|p| p.replace(Some(os))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every field of a table, so a check covers a field added later without being told about it.
    fn strings(w: &Words) -> Vec<(&'static str, &'static str)> {
        let Words {
            file_manager,
            show_in_file_manager,
            package_manager,
            your_credential_store,
            presence_check,
            this_computer,
            the_computer,
            computer,
            stay_in_tray,
            screen_recording,
            snipping_tool_note,
            computer_use_note,
            trash,
            dictate_fallback,
            browser_unavailable,
            quit_app,
            banners_off_note,
        } = *w;
        // Said by one platform only: the other's blank is not a blank wording.
        let nothing = "(says nothing)";
        vec![
            ("file_manager", file_manager),
            ("show_in_file_manager", show_in_file_manager),
            ("package_manager", package_manager),
            ("your_credential_store", your_credential_store),
            ("presence_check", presence_check),
            ("this_computer", this_computer),
            ("the_computer", the_computer),
            ("computer", computer),
            (
                "stay_in_tray_label",
                stay_in_tray.map_or(nothing, |(label, _)| label),
            ),
            (
                "stay_in_tray_note",
                stay_in_tray.map_or(nothing, |(_, note)| note),
            ),
            (
                "screen_recording_label",
                screen_recording.map_or(nothing, |(label, _)| label),
            ),
            (
                "screen_recording_note",
                screen_recording.map_or(nothing, |(_, note)| note),
            ),
            ("snipping_tool_note", snipping_tool_note.unwrap_or(nothing)),
            ("computer_use_note", computer_use_note.unwrap_or(nothing)),
            ("trash", trash),
            ("dictate_fallback", dictate_fallback.unwrap_or(nothing)),
            ("browser_unavailable", browser_unavailable),
            ("quit_app", quit_app),
            ("banners_off_note", banners_off_note),
        ]
    }

    #[test]
    fn the_windows_table_names_nothing_from_the_mac() {
        for (field, text) in strings(&for_platform(true)) {
            for word in [
                "Finder",
                "Dock",
                "Keychain",
                "macOS",
                "Mac",
                "Spotlight",
                "menu bar",
                "Menu bar",
                "Homebrew",
                "Trash",
            ] {
                assert!(
                    !text.contains(word),
                    "Windows `{field}` still says {word}: {text}"
                );
            }
        }
    }

    #[test]
    fn the_macos_table_names_nothing_from_windows() {
        for (field, text) in strings(&for_platform(false)) {
            for word in [
                "File Explorer",
                "Taskbar",
                "taskbar",
                "Credential Manager",
                "Windows",
                "WinGet",
                "PC",
                "tray",
                "Recycle Bin",
                "Snipping Tool",
            ] {
                assert!(!text.contains(word), "macOS `{field}` says {word}: {text}");
            }
        }
    }

    #[test]
    fn no_field_is_left_blank_or_shared_where_the_platforms_differ() {
        let (mac, win) = (strings(&for_platform(false)), strings(&for_platform(true)));
        for ((field, m), (_, w)) in mac.into_iter().zip(win) {
            assert!(!m.is_empty() && !w.is_empty(), "`{field}` is blank");
            assert_ne!(
                m, w,
                "`{field}` reads the same on both: it needn't be in the table"
            );
        }
    }

    #[test]
    fn macos_reads_as_it_always_has() {
        let w = for_platform(false);
        assert_eq!(w.show_in_file_manager, "Show in Finder");
        assert_eq!(w.your_credential_store, "your Keychain");
        assert_eq!(
            format!("Approve with {}", w.presence_check),
            "Approve with Touch ID"
        );
        assert_eq!(w.this_computer, "this Mac");
        assert_eq!(w.the_computer, "the Mac");
        assert_eq!(
            w.dictate_fallback, None,
            "a Mac build that can't dictate hides the mic"
        );
        assert_eq!(
            w.browser_unavailable,
            "The embedded browser isn't available on this system."
        );
        assert_eq!(w.quit_app, "Quit Trek");
        assert_eq!(
            w.screen_recording,
            Some((
                "Screen Recording",
                "macOS asks once; snapshots of other apps need it."
            ))
        );
        assert_eq!(
            w.snipping_tool_note, None,
            "the Mac's Snapshots page has every row"
        );
        assert_eq!(
            w.computer_use_note, None,
            "the Mac's Tools page has the two permissions"
        );
        assert_eq!(format!("Move to the {}", w.trash), "Move to the Trash");
        assert_eq!(
            format!("Saved in {}", w.your_credential_store),
            "Saved in your Keychain"
        );
        assert_eq!(
            format!("Runs on {}, nothing is billed", w.this_computer),
            "Runs on this Mac, nothing is billed"
        );
    }

    #[test]
    fn windows_names_its_own_things() {
        let w = for_platform(true);
        assert_eq!(w.show_in_file_manager, "Show in File Explorer");
        assert_eq!(w.dictate_fallback, Some("Press Win+H to dictate"));
        assert_eq!(w.quit_app, "Exit Trek", "Windows apps exit; a Mac's quit");
        assert_eq!(
            w.screen_recording, None,
            "Windows has no permission to capture the screen"
        );
        assert!(
            w.snipping_tool_note
                .is_some_and(|n| n.contains("Snipping Tool decides") && n.contains("PNG"))
        );
        assert!(
            w.computer_use_note
                .is_some_and(|n| n.contains("asks for no permission"))
        );
        assert_eq!(
            format!("Move to the {}", w.trash),
            "Move to the Recycle Bin"
        );
        assert_eq!(
            format!("Saved in {}", w.your_credential_store),
            "Saved in Windows Credential Manager"
        );
        assert_eq!(
            format!("Runs on {}, nothing is billed", w.this_computer),
            "Runs on this PC, nothing is billed"
        );
    }

    #[test]
    fn this_platform_gets_its_own_table() {
        assert_eq!(*words(), for_os(Os::here()));
        assert_eq!(is_windows(), cfg!(windows));
        assert_eq!(is_linux(), cfg!(target_os = "linux"));
        assert_eq!(is_mac(), cfg!(target_os = "macos"));
    }

    #[test]
    fn a_test_can_pretend_to_be_any_platform() {
        for windows in [true, false] {
            let _guard = pretend(windows);
            assert_eq!(is_windows(), windows);
            assert_eq!(*words(), for_platform(windows));
        }
        for pretended in [Os::Mac, Os::Windows, Os::Linux] {
            let _guard = pretend_os(pretended);
            assert_eq!(os(), pretended);
            assert_eq!(*words(), for_os(pretended));
        }
    }

    #[test]
    fn the_linux_table_names_nothing_from_the_mac_or_windows() {
        for (field, text) in strings(&for_os(Os::Linux)) {
            for word in [
                "Finder",
                "Dock",
                "Keychain",
                "macOS",
                "Mac",
                "Spotlight",
                "menu bar",
                "Menu bar",
                "Homebrew",
                "File Explorer",
                "Taskbar",
                "taskbar",
                "Credential Manager",
                "Windows",
                "WinGet",
                "PC",
                "Recycle Bin",
                "Snipping Tool",
                "Win+H",
                "WebView2",
            ] {
                assert!(!text.contains(word), "Linux `{field}` says {word}: {text}");
            }
        }
    }

    #[test]
    fn linux_names_its_own_things() {
        let w = for_os(Os::Linux);
        assert_eq!(
            format!("Runs on {}", w.this_computer),
            "Runs on this computer"
        );
        assert_eq!(
            format!("Saved in {}", w.your_credential_store),
            "Saved in your keyring"
        );
        assert_eq!(w.dictate_fallback, None, "no system dictation to point at");
        assert!(w.stay_in_tray.is_some(), "no Dock keeps Trek up");
        assert!(w.browser_unavailable.contains("WebKitGTK"));
        assert_eq!(w.screen_recording, None);
        assert_eq!(w.snipping_tool_note, None);
        for (field, text) in strings(&w) {
            assert!(!text.is_empty(), "`{field}` is blank");
        }
    }

    /// What no visible string may spell out: each has a field in the table, so a hard-coded one is
    /// a Finder on a Windows window.
    const MAC_ONLY: [&str; 7] = [
        "Finder",
        "Dock badge",
        "menu bar icon",
        "Menu bar icon",
        "Keychain",
        "this Mac",
        "Match macOS",
    ];

    /// No wording of the Mac reaches the screen without passing the table: no line of the app's own
    /// code (outside comments, logs, tests and this file) spells one of `MAC_ONLY`. A line that
    /// names the thing on purpose (an app's own name, handed to `open -a`) says `words: ok` in a
    /// comment on it.
    #[test]
    fn no_visible_string_names_a_mac_thing_outside_the_table() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|n| n != "tests") {
                        walk(&path, out);
                    }
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.file_name().is_some_and(|n| n != "words.rs")
                {
                    out.push(path);
                }
            }
        }
        let mut files = vec![];
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../trek-app/src"),
            &mut files,
        );
        assert!(files.len() > 50, "found {} files", files.len());
        let mut found = vec![];
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            for (n, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("#[cfg(test)]")
                    && text
                        .lines()
                        .nth(n + 1)
                        .is_some_and(|next| next.trim_start().starts_with("mod "))
                {
                    break; // the test module closes the file
                }
                let code = match line.find("//") {
                    // A `//` inside a string (a URL) isn't a comment.
                    Some(at) if line[..at].matches('"').count() % 2 == 0 => &line[..at],
                    _ => line,
                };
                if line.contains("words: ok")
                    || code.contains("tracing::")
                    || code.trim().is_empty()
                {
                    continue;
                }
                if let Some(word) = MAC_ONLY.iter().find(|w| code.contains(**w)) {
                    found.push(format!(
                        "{}:{}: {word}: {}",
                        path.strip_prefix(env!("CARGO_MANIFEST_DIR"))
                            .unwrap()
                            .display(),
                        n + 1,
                        line.trim()
                    ));
                }
            }
        }
        assert!(
            found.is_empty(),
            "Mac wording shown as it is (use crate::words()):\n{}",
            found.join("\n")
        );
    }
}
