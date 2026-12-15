//! One idea, one icon. The places and things Trek names everywhere (a Settings page, a sidebar
//! row, a menu item, a panel's tool) each have a [`Mark`], and every surface draws it from here,
//! so Skills look like Skills wherever they turn up and no icon stands for two of them.

use crate::assets::Lucide;
use gpui_kit::SharedString;
use gpui_kit::component::{IconName, IconNamed};

/// Something Trek names in more than one place, by what it is rather than by its drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mark {
    /// Start a thread, or a chat in the editor.
    NewThread,
    Basecamp,
    Notes,
    Study,
    /// Trek's bots: one of their own soft creatures, drawn for Trek (`icons/bots.svg`).
    Bots,
    /// The CV a bot of the owner's works from, and what it drafts.
    Cv,
    /// Agents, their accounts and their logins.
    Agents,
    /// Models: by API key, and on this computer.
    Models,
    Skills,
    /// Trek plugins. An extension of the Browser's isn't one ([`Mark::Extensions`]).
    Plugins,
    /// The Browser's extensions, by the piece every browser marks them with.
    Extensions,
    Permissions,
    Connections,
    /// Tools an agent works with.
    Tools,
    /// Passwords, keys and tokens, and where they're kept.
    Passwords,
    Passkeys,
    Phone,
    /// The iOS Simulator: a phone on this computer.
    Simulator,
    Import,
    Project,
    General,
    Appearance,
    Notifications,
    Shortcuts,
    Snapshots,
    Updates,
    Privacy,
    About,
    /// What's left of setting Trek up.
    Setup,
    /// An interactive artifact an agent made.
    Artifact,
    WhatsNew,
    Feedback,
}

impl Mark {
    pub const ALL: [Mark; 32] = [
        Mark::NewThread,
        Mark::Basecamp,
        Mark::Notes,
        Mark::Study,
        Mark::Bots,
        Mark::Cv,
        Mark::Agents,
        Mark::Models,
        Mark::Skills,
        Mark::Plugins,
        Mark::Extensions,
        Mark::Permissions,
        Mark::Connections,
        Mark::Tools,
        Mark::Passwords,
        Mark::Passkeys,
        Mark::Phone,
        Mark::Simulator,
        Mark::Import,
        Mark::Project,
        Mark::General,
        Mark::Appearance,
        Mark::Notifications,
        Mark::Shortcuts,
        Mark::Snapshots,
        Mark::Updates,
        Mark::Privacy,
        Mark::About,
        Mark::Setup,
        Mark::Artifact,
        Mark::WhatsNew,
        Mark::Feedback,
    ];
}

impl IconNamed for Mark {
    fn path(self) -> SharedString {
        match self {
            Mark::NewThread => Lucide::SquarePen.path(),
            Mark::Basecamp => Lucide::Tent.path(),
            Mark::Notes => Lucide::NotebookPen.path(),
            Mark::Study => Lucide::GraduationCap.path(),
            Mark::Bots => "icons/bots.svg".into(),
            Mark::Cv => Lucide::FileUser.path(),
            Mark::Agents => Lucide::CircleUserRound.path(),
            Mark::Models => Lucide::Box.path(),
            Mark::Skills => Lucide::ScrollText.path(),
            Mark::Plugins => Lucide::Blocks.path(),
            Mark::Extensions => Lucide::Puzzle.path(),
            Mark::Permissions => Lucide::ShieldCheck.path(),
            Mark::Connections => Lucide::Plug.path(),
            Mark::Tools => Lucide::Wrench.path(),
            Mark::Passwords => Lucide::KeyRound.path(),
            Mark::Passkeys => Lucide::FingerprintPattern.path(),
            Mark::Phone => Lucide::Smartphone.path(),
            Mark::Simulator => Lucide::MonitorSmartphone.path(),
            Mark::Import => IconName::ArrowDown.path(),
            Mark::Project => Lucide::FolderCog.path(),
            Mark::General => IconName::Settings2.path(),
            Mark::Appearance => Lucide::Palette.path(),
            Mark::Notifications => IconName::Bell.path(),
            Mark::Shortcuts => Lucide::Keyboard.path(),
            Mark::Snapshots => Lucide::Camera.path(),
            Mark::Updates => Lucide::RefreshCw.path(),
            Mark::Privacy => Lucide::Shield.path(),
            Mark::About => IconName::Info.path(),
            Mark::Setup => Lucide::ClipboardCheck.path(),
            Mark::Artifact => Lucide::Shapes.path(),
            Mark::WhatsNew => Lucide::Gift.path(),
            Mark::Feedback => Lucide::Megaphone.path(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{IconNamed as _, Mark};
    use gpui_kit::AssetSource as _;
    use std::collections::HashMap;

    #[test]
    fn every_mark_has_an_icon_of_its_own_and_trek_carries_it() {
        let mut seen: HashMap<String, Mark> = HashMap::new();
        for mark in Mark::ALL {
            let path = mark.path().to_string();
            assert!(
                crate::assets::Assets.load(&path).is_ok_and(|f| f.is_some()),
                "{mark:?}: {path} isn't in the app"
            );
            if let Some(other) = seen.insert(path.clone(), mark) {
                panic!("{mark:?} and {other:?} are both {path}");
            }
        }
    }

    /// The icons that stand for an idea of Trek's are drawn through its `Mark`: named straight
    /// from the catalog, one soon means something else again.
    #[test]
    fn a_marks_icon_is_not_drawn_for_anything_else() {
        // The ones that mean one thing in Trek. The rest (a plus, a check, a folder, the arrow
        // Import shares with "down") are plain signs, free to use.
        const OURS: [&str; 13] = [
            "FileUser",
            "Bot",
            "Puzzle",
            "Sparkle",
            "Cpu",
            "Blocks",
            "ScrollText",
            "CircleUserRound",
            "Box",
            "SquarePen",
            "ClipboardCheck",
            "Shapes",
            "MonitorSmartphone",
        ];
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = vec![];
        let mut dirs = vec![src];
        while let Some(at) = dirs.pop() {
            if at.is_dir() {
                dirs.extend(std::fs::read_dir(&at).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            if at.file_name().is_some_and(|f| f == "icons.rs") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&at) else {
                continue;
            };
            for (n, line) in text.lines().enumerate() {
                for prefix in ["Lucide::", "IconName::"] {
                    for (i, _) in line.match_indices(prefix) {
                        let name: String = line[i + prefix.len()..]
                            .chars()
                            .take_while(|c| c.is_ascii_alphanumeric())
                            .collect();
                        if OURS.contains(&name.as_str()) {
                            found.push(format!("{}:{}: {name}", at.display(), n + 1));
                        }
                    }
                }
            }
        }
        assert!(found.is_empty(), "draw these as a `Mark`: {found:#?}");
    }
}
