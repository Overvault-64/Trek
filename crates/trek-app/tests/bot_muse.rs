//! Muse in Bots (`bots/muse.rs`, `workspace/bot_muse.rs`): one per person, its page the person's
//! alone. There's no native window here for a web view to live in, so what its page does on
//! screen is `panels/browser/fixtures/muse_check.py`'s to check, in the isolated app; what's
//! checked here is that nothing but the person gets to it.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use serde_json::json;
use trek_app::ipc::Reply;
use trek_app::panels::browser::AgentCall;
use trek_app::workspace::PanelTool;
use trek_core::bots::{Platform, muse, profiles};
use trek_core::types::HandHolding;
use trek_remote as tr;

/// Muse added and on screen: its id.
fn add(trek: &Trek, cx: &mut TestAppContext) -> String {
    let id = trek.update(cx, |ws, cx| {
        let id = ws.bot_add_muse(cx).expect("added");
        ws.open_bots(cx);
        ws.select_bot(Some(id.clone()), cx);
        id
    });
    trek.render(cx);
    id
}

fn call(method: &str, tx: &async_channel::Sender<Reply>) -> AgentCall {
    AgentCall::new(
        "thread".into(),
        "A thread".into(),
        method.into(),
        json!({ "url": muse::HOME, "script": "document.cookie" }),
        HandHolding::FullAccess,
        None,
        true,
        tx.clone(),
    )
}

fn refused(rx: &async_channel::Receiver<Reply>) -> Option<String> {
    while let Ok(reply) = rx.try_recv() {
        if let Reply::Done(Err(why)) = reply {
            return Some(why);
        }
    }
    None
}

#[test]
fn theres_one_muse_with_nothing_to_fill_in() {
    run(async |cx| {
        let trek = open(cx);
        let id = add(&trek, cx);
        assert!(trek.visible(cx, "muse-page"));
        assert!(trek.visible(cx, "muse-reload"));
        assert!(
            !trek.visible(cx, "bot-composer"),
            "it's typed to on its own page"
        );
        let again = trek.update(cx, |ws, cx| ws.bot_add_muse(cx).unwrap());
        assert_eq!(again, id);
        trek.read(cx, |ws, _| {
            let muses = (ws.bots.bots.iter()).filter(|b| b.platform == Platform::Muse);
            assert_eq!(muses.count(), 1);
            assert!(ws.bots.missing_keys.is_empty(), "there's no key to miss");
        });
    });
}

#[test]
fn no_agent_tool_reads_or_drives_muses_page() {
    run(async |cx| {
        let trek = open(cx);
        let id = add(&trek, cx);
        let bots = cx.read(|cx| trek.root.read(cx).bots.clone());
        let page = (cx.read(|cx| bots.read(cx).muse_panel())).expect("Muse's page");

        // The tools go to the tools panel's Browser, which is never Muse's page.
        let (tx, rx) = async_channel::unbounded();
        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.window(cx, |window, cx| {
            panel.update(cx, |p, cx| {
                p.open_tool(PanelTool::Browser, window, cx);
                p.browser_call(call("browser_tabs", &tx), window, cx)
            })
        });
        let theirs = (cx.read(|cx| panel.read(cx).browser())).expect("the agents' Browser");
        assert_ne!(theirs.entity_id(), page.entity_id());

        // Handed Muse's page itself, every one of them is refused.
        while rx.try_recv().is_ok() {}
        for method in [
            "browser_tabs",
            "browser_open",
            "browser_snapshot",
            "browser_text",
            "browser_screenshot",
            "browser_eval",
            "browser_click",
            "browser_type",
            "browser_press",
            "browser_switch",
            "browser_close",
        ] {
            trek.window(cx, |window, cx| {
                page.update(cx, |p, cx| p.agent_call(call(method, &tx), window, cx))
            });
            let why = refused(&rx).unwrap_or_else(|| panic!("{method} was let through"));
            assert_eq!(why, "That page is the user's own.", "{method}");
        }

        // And its sign-in opens in no other Browser: a tab that names its profile (a bot's call,
        // or a kept tabs file somebody wrote) opens without it.
        cx.read(|cx| {
            assert!(theirs.read(cx).kept_to_its_page(&id, cx));
            assert!(!page.read(cx).kept_to_its_page(&id, cx), "but its own");
            assert!(!theirs.read(cx).kept_to_its_page("another-bot", cx));
        });
    });
}

#[test]
fn removing_muse_takes_its_sign_in_and_the_phone_lists_none() {
    run(async |cx| {
        let trek = open(cx);
        let id = add(&trek, cx);
        // The phone has Muse's own app: Trek's lists no chat it couldn't show.
        let (reply, mut rx) = tokio::sync::oneshot::channel();
        trek.update(cx, |ws, cx| {
            ws.remote_request(tr::HostRequest::Bots { reply }, cx)
        });
        cx.run_until_parked();
        let list: tr::BotsList = rx.try_recv().expect("answered").unwrap();
        assert!(list.bots.iter().all(|b| b.id != id));
        assert!(list.platforms.iter().all(|p| p.key != "muse"));

        trek.update(cx, |ws, cx| ws.bot_remove(&id, cx));
        assert_eq!(
            profiles::left(),
            vec![id.clone()],
            "until the system lets go of its data"
        );
        trek.render(cx);
        let bots = cx.read(|cx| trek.root.read(cx).bots.clone());
        assert!(
            cx.read(|cx| bots.read(cx).muse_panel().is_none()),
            "its page went with it"
        );
        // Added again it's a new bot, with a profile of its own: signed out.
        assert_ne!(add(&trek, cx), id);
    });
}
