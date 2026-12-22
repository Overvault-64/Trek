//! What one damaged row in the database may cost (that row, for now) and what a deleted thread may
//! leave behind (nothing). Through what the app calls, on a file another program has written in.

use rusqlite::{Connection, params};
use std::path::PathBuf;
use trek_core::store::{Item, Store, Thread, ToolStatus};
use trek_core::types::{AgentId, Effort, HandHolding, TokenUsage};

struct Disk(PathBuf);

impl Disk {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("trek-damaged-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Disk(dir)
    }

    fn store(&self) -> Store {
        Store::open(&self.0.join("trek.sqlite")).unwrap()
    }

    /// Change the file as a damaged disk would: past Trek and the index it keeps in step.
    fn damage(&self, sql: &str, of: &str) {
        let c = Connection::open(self.0.join("trek.sqlite")).unwrap();
        c.execute_batch("DROP TRIGGER IF EXISTS items_search_update")
            .unwrap();
        assert_eq!(c.execute(sql, [of]).unwrap(), 1);
    }

    fn count(&self, sql: &str) -> i64 {
        let c = Connection::open(self.0.join("trek.sqlite")).unwrap();
        c.query_row(sql, [], |r| r.get(0)).unwrap()
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn user(text: &str, at: i64) -> Item {
    Item::User {
        text: text.into(),
        images: vec![],
        at: Some(at),
        resume: None,
        aside: false,
    }
}

fn thread(s: &Store, side_of: Option<&str>, text: &str) -> Thread {
    let (effort, level) = (Effort::High, HandHolding::Auto);
    let mut t = s
        .create_thread(None, AgentId::Codex, None, effort, level)
        .unwrap();
    t.title = format!("{text} title");
    t.side_of = side_of.map(str::to_string);
    s.save_thread(&t).unwrap();
    let call = Item::Tool {
        id: "c".into(),
        title: "Bash".into(),
        detail: format!("echo {text}"),
        output: String::new(),
        status: ToolStatus::Done,
    };
    let ids = [format!("{}-1", t.id), format!("{}-2", t.id)];
    let items = [(ids[0].as_str(), &user(text, 5)), (ids[1].as_str(), &call)];
    s.append_items(&t.id, items).unwrap();
    t
}

/// What a launch does with the store, and what goes on behind it.
fn launch(s: &Store) {
    s.close_interrupted_turns().unwrap();
    s.drop_orphan_side_chats().unwrap();
    while s.backfill_search(100).unwrap() {}
    s.prune_search().unwrap();
}

#[test]
fn one_damaged_thread_leaves_the_others_listed() {
    let disk = Disk::new();
    let s = disk.store();
    let (hurt, whole) = (thread(&s, None, "badger"), thread(&s, None, "otter"));
    disk.damage("UPDATE threads SET effort = x'ff' WHERE id = ?1", &hurt.id);
    launch(&s);
    let listed: Vec<String> = s.threads().unwrap().into_iter().map(|t| t.id).collect();
    assert_eq!(listed, [whole.id]);
    assert_eq!(disk.count("SELECT COUNT(*) FROM threads"), 2);
}

/// Rules another computer's agent brought for a thread don't fall away with a damaged row.
#[test]
fn what_came_with_a_thread_from_another_computer_stays_known() {
    let disk = Disk::new();
    let s = disk.store();
    s.set_machine_start("a", Some("{}")).unwrap();
    s.set_machine_start("b", Some("{}")).unwrap();
    disk.damage(
        "UPDATE machine_starts SET data = x'ff' WHERE thread_id = ?1",
        "b",
    );
    let mut all = s.machine_starts().unwrap_or_default();
    all.sort();
    assert_eq!(
        all,
        [("a".into(), "{}".into()), ("b".into(), String::new())]
    );
    assert_eq!(s.machine_start("b").unwrap(), Some(String::new()));
}
