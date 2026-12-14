//! What a project's folder says of it: whether it's a Git repository, and the `owner/repo` its
//! origin remote names.
//!
//! Every list of projects shows these, and the window's own thread reads that list, so reading
//! them must never wait. A folder synced to iCloud Drive or OneDrive can have its files only in
//! the cloud: the system gives them back when they're read, and the one who reads waits for the
//! download, ten seconds or fifty. [`of`] says what it can without that; [`fetch`] is the read
//! that may wait, for a background thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// `owner/repo` from the origin remote, when there is one.
    pub remote: Option<String>,
    pub is_repo: bool,
}

/// The config file as it was when it was read: while it's the same, so are the facts.
type Stamp = (Option<SystemTime>, u64);

/// What was read, by project folder. A file sent back to the cloud keeps its size and time, so
/// one read once is known from then on.
static READ: LazyLock<Mutex<HashMap<PathBuf, (Stamp, Facts)>>> = LazyLock::new(Mutex::default);

/// `path`'s facts without waiting for anything, and whether that's all of them: `false` when
/// its files are only in the cloud and weren't read before ([`fetch`] them).
pub fn of(path: &Path) -> (Facts, bool) {
    look(path, &in_the_cloud, false)
}

/// `path`'s facts, its files brought back from the cloud if need be. Waits for as long as that
/// takes: never on the window's thread.
pub fn fetch(path: &Path) -> Facts {
    look(path, &in_the_cloud, true).0
}

fn look(path: &Path, cloud: &dyn Fn(&Path) -> bool, wait: bool) -> (Facts, bool) {
    let known = || {
        let read = READ.lock().unwrap_or_else(PoisonError::into_inner);
        read.get(path).cloned()
    };
    // Looking into a folder that's in the cloud waits as reading a file does. It was a project
    // when it was here: until it's back it counts as one, rather than leaving the list.
    let away = || match known() {
        Some((_, facts)) => (facts, true),
        None => (
            Facts {
                remote: None,
                is_repo: true,
            },
            false,
        ),
    };
    let git = path.join(".git");
    if !wait && (above(path).any(|p| cloud(p)) || cloud(&git)) {
        return away();
    }
    if !git.exists() {
        return (Facts::default(), true);
    }
    let config = git.join("config");
    // A worktree's `.git` is a file: no config in it, and no remote of its own.
    let Ok(meta) = std::fs::metadata(&config) else {
        return (
            Facts {
                remote: None,
                is_repo: true,
            },
            true,
        );
    };
    let stamp = (meta.modified().ok(), meta.len());
    if let Some((_, facts)) = known().filter(|(at, _)| *at == stamp) {
        return (facts, true);
    }
    if !wait && cloud(&config) {
        return match known() {
            // Changed on another computer since: the old answer until the new one is here.
            Some((_, facts)) => (facts, false),
            None => away(),
        };
    }
    let Ok(text) = std::fs::read_to_string(&config) else {
        return (
            Facts {
                remote: None,
                is_repo: true,
            },
            true,
        );
    };
    let facts = Facts {
        remote: origin(&text),
        is_repo: true,
    };
    READ.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_path_buf(), (stamp, facts.clone()));
    (facts, true)
}

/// `path` and the folders it's in, outermost first, below the user's own folder (which is here).
fn above(path: &Path) -> impl Iterator<Item = &Path> {
    let home = crate::paths::home();
    let mut out: Vec<&Path> = path
        .ancestors()
        .take_while(|p| **p != *home && p.parent().is_some())
        .collect();
    out.reverse();
    out.into_iter()
}

/// `owner/repo` in a Git config's origin URL (https or ssh).
pub fn origin(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_origin = l == "[remote \"origin\"]";
        } else if in_origin && let Some(url) = l.strip_prefix("url = ") {
            let tail = url.trim_end_matches(".git").replace(':', "/");
            let parts: Vec<&str> = tail.rsplit('/').take(2).collect();
            if parts.len() == 2 {
                return Some(format!("{}/{}", parts[1], parts[0]));
            }
        }
    }
    None
}

/// The file or folder at `path` is in the cloud, its data not on this computer: reading it would
/// wait for a download. Asking this doesn't.
pub fn in_the_cloud(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt as _;
        /// `SF_DATALESS` (`sys/stat.h`): iCloud Drive, and any other file provider's.
        const DATALESS: u32 = 0x4000_0000;
        meta.st_flags() & DATALESS != 0
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        is_online_only(meta.file_attributes())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = meta;
        false
    }
}

/// `FILE_ATTRIBUTE_OFFLINE`, `…_RECALL_ON_OPEN` or `…_RECALL_ON_DATA_ACCESS`: the data isn't on
/// the disk (Windows).
pub fn is_online_only(attributes: u32) -> bool {
    const OFFLINE: u32 = 0x0000_1000;
    const RECALL_ON_OPEN: u32 = 0x0004_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of this test's own, gone with it.
    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Folder {
            let dir = std::env::temp_dir().join(format!("trek-facts-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn repo(dir: &Path, name: &str, owner: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::create_dir_all(path.join(".git")).unwrap();
        write(&path, owner);
        path
    }

    fn write(path: &Path, owner: &str) {
        let text = format!(
            "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = https://github.com/{owner}/app.git\n"
        );
        std::fs::write(path.join(".git/config"), text).unwrap();
    }

    fn facts(remote: Option<&str>) -> Facts {
        Facts {
            remote: remote.map(Into::into),
            is_repo: true,
        }
    }

    #[test]
    fn a_file_in_the_cloud_is_never_read_until_its_fetched() {
        let dir = Folder::new();
        let path = repo(&dir.0, "a", "someone");
        let config = path.join(".git/config");
        let cloud = |p: &Path| p == config;
        // The project is listed, and said to want a fetch.
        assert_eq!(look(&path, &cloud, false), (facts(None), false));
        assert_eq!(look(&path, &cloud, true).0, facts(Some("someone/app")));
        // Read once, it's known, still in the cloud or not.
        let known = (facts(Some("someone/app")), true);
        assert_eq!(look(&path, &cloud, false), known);
        assert_eq!(look(&path, &|_| false, false), known);
        // Changed on another computer: the old name until the new one is fetched.
        write(&path, "somebody-else");
        let (old, whole) = look(&path, &cloud, false);
        assert_eq!((old, whole), (facts(Some("someone/app")), false));
        look(&path, &cloud, true);
        let (new, whole) = look(&path, &cloud, false);
        assert_eq!((new, whole), (facts(Some("somebody-else/app")), true));
    }

    #[test]
    fn a_folder_in_the_cloud_isnt_looked_into() {
        let dir = Folder::new();
        let path = repo(&dir.0, "b", "someone");
        for away in [dir.0.clone(), path.clone(), path.join(".git")] {
            let asked = std::cell::RefCell::new(vec![]);
            let cloud = |p: &Path| {
                asked.borrow_mut().push(p.to_path_buf());
                p == away
            };
            assert_eq!(look(&path, &cloud, false), (facts(None), false));
            // It stopped there: asking about anything further in would have waited.
            assert_eq!(asked.borrow().last(), Some(&away));
        }
    }

    #[test]
    fn a_config_here_is_read_again_only_when_it_changes() {
        let dir = Folder::new();
        let path = repo(&dir.0, "c", "one");
        assert_eq!(of(&path), (facts(Some("one/app")), true));
        write(&path, "another");
        assert_eq!(of(&path), (facts(Some("another/app")), true));
        std::fs::remove_dir_all(path.join(".git")).unwrap();
        assert_eq!(of(&path), (Facts::default(), true));
        // A worktree's `.git` is a file.
        std::fs::write(path.join(".git"), "gitdir: elsewhere").unwrap();
        assert_eq!(of(&path), (facts(None), true));
    }
}
