//! Bots and Connections from the phone (`remote/integrations.rs`): the rows say what the Mac's
//! pages say, adding and removing works through the same calls, and what the phone types for a
//! credential ends up in the keychain and nowhere else (not in the settings, the bots file, or
//! a reply). A Telegram that lives in memory (`trek_core::bots::fake`) stands in for the real one;
//! no token here was ever a real one.

mod common;

use common::{open, run};
use trek_app::workspace::bots::Unsent;
use trek_app::workspace::{McpCheck, McpSignIn, ThreadState};
use trek_core::bots::{Platform, fake};
use trek_core::mcp_catalog;
use trek_remote as tr;

fn ask<T>(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}

async fn ask_later<T>(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    let deadline = std::time::Instant::now() + common::REAL_TIME_LIMIT;
    loop {
        cx.run_until_parked();
        if let Ok(answer) = rx.try_recv() {
            return answer;
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        cx.background_executor
            .timer(std::time::Duration::from_millis(20))
            .await;
    }
}

fn bots(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext) -> tr::BotsList {
    ask(trek, cx, |reply| tr::HostRequest::Bots { reply }).unwrap()
}

fn connections(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext) -> tr::ConnectionsList {
    ask(trek, cx, |reply| tr::HostRequest::Connections { reply }).unwrap()
}

#[test]
fn the_mac_offers_both_sections_to_phones() {
    let all = tr::feature::ALL;
    assert!(all.contains(&tr::feature::BOTS));
    assert!(all.contains(&tr::feature::CONNECTIONS));
}

#[test]
fn the_phone_makes_pauses_and_removes_a_trek_bot() {
    run(async |cx| {
        let trek = open(cx);
        let list = bots(&trek, cx);
        assert!(list.bots.is_empty());
        // Add offers every platform, Trek's own first, and New bot's roles and characters.
        assert_eq!(list.platforms.first().map(|p| p.key.as_str()), Some("trek"));
        assert!(
            list.platforms.iter().any(|p| p.key == "telegram"
                && p.credential.as_deref() == Some("Bot token from @BotFather"))
        );
        let mausbot = list.platforms.iter().find(|p| p.key == "mausbot").unwrap();
        assert!(mausbot.signs_in && mausbot.credential.is_none() && !mausbot.names_bot);
        assert_eq!(list.roles.first().map(|r| r.name.as_str()), Some("Maple"));
        // One template can be picked on the Mac alone, where what it uses is given.
        assert!(list.roles.iter().all(|r| r.key != "career"));
        assert_eq!(list.pals.len(), 8);

        let made = ask(&trek, cx, |reply| tr::HostRequest::BotHire {
            req: tr::BotHireRequest {
                role_key: "docs".into(),
                name: "Quill".into(),
                instructions: "Keep the README current.".into(),
                schedule: "daily 09:00".into(),
                ..Default::default()
            },
            reply,
        })
        .unwrap();
        let quill = made.bots.iter().find(|b| b.name == "Quill").expect("made");
        assert_eq!(quill.platform, "trek");
        assert_eq!(
            quill.detail, "Docs and notes",
            "the role's title, as New bot gives it"
        );
        assert!(quill.on && quill.can_pause);
        assert_eq!(quill.state, tr::BotState::Connected);
        assert_eq!(quill.words, "On a timer");
        let id = quill.id.clone();
        let schedule = trek.read(cx, |ws, _| {
            ws.bot(&id)
                .and_then(|b| b.trek.as_ref())
                .and_then(|t| t.schedule)
        });
        assert!(
            schedule.is_some(),
            "its schedule, parsed as the Mac's field parses it"
        );

        // Left blank it works when it's messaged, as the phone's form says, whatever the role.
        let made = ask(&trek, cx, |reply| tr::HostRequest::BotHire {
            req: tr::BotHireRequest {
                role_key: "brief".into(),
                name: "Maple".into(),
                ..Default::default()
            },
            reply,
        })
        .unwrap();
        let maple = made.bots.iter().find(|b| b.name == "Maple").expect("made");
        assert_ne!(maple.words, "On a timer");
        let routine = trek.read(cx, |ws, _| {
            let t = ws.bot(&maple.id).and_then(|b| b.trek.clone()).unwrap();
            assert!(t.schedule.is_none());
            t.routine
        });
        assert_eq!(routine, "List what needs me today, most urgent first.");

        // A schedule that isn't one is refused in the field's words.
        let bad = ask(&trek, cx, |reply| tr::HostRequest::BotHire {
            req: tr::BotHireRequest {
                name: "Wren".into(),
                schedule: "whenever".into(),
                ..Default::default()
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(bad.code, tr::ErrorCode::BadRequest);

        let paused = ask(&trek, cx, |reply| tr::HostRequest::BotAction {
            req: tr::BotActionRequest::Pause { bot_id: id.clone() },
            reply,
        })
        .unwrap();
        let row = paused.bots.iter().find(|b| b.id == id).unwrap();
        assert!(!row.on);
        assert_eq!(row.state, tr::BotState::Paused);
        assert_eq!(row.words, "Paused");

        let gone = ask(&trek, cx, |reply| tr::HostRequest::BotAction {
            req: tr::BotActionRequest::Remove { bot_id: id.clone() },
            reply,
        })
        .unwrap();
        assert!(gone.bots.iter().all(|b| b.id != id));
        let again = ask(&trek, cx, |reply| tr::HostRequest::BotAction {
            req: tr::BotActionRequest::Pause { bot_id: id.clone() },
            reply,
        })
        .unwrap_err();
        assert_eq!(again.code, tr::ErrorCode::NotFound);
    });
}

#[test]
fn a_bot_token_from_the_phone_is_checked_once_and_kept_only_in_the_keychain() {
    run(async |cx| {
        let trek = open(cx);
        let tg = fake::Telegram::default();
        trek.update(cx, |ws, _| ws.bots_stand_in(Platform::Telegram, tg.arc()));
        let token = fake::telegram_token();

        // No token: refused before anything is asked.
        let none = ask(&trek, cx, |reply| tr::HostRequest::BotCheck {
            req: tr::BotCheckRequest {
                platform: "telegram".into(),
                ..Default::default()
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(none.code, tr::ErrorCode::BadRequest);

        let check = ask_later(&trek, cx, |reply| tr::HostRequest::BotCheck {
            req: tr::BotCheckRequest {
                platform: "telegram".into(),
                secret: Some(tr::Secret::new(token.clone())),
                ..Default::default()
            },
            reply,
        })
        .await
        .unwrap();
        assert_eq!(check.error, None);
        let account = check.account.clone().expect("the account");
        let remote = account.bots.first().expect("its bot").clone();
        assert_eq!(remote.id, fake::BOT_ID.to_string());
        assert!(!remote.added);
        let reply_text =
            tr::ServerEnvelope::push(tr::ServerMessage::BotCheck(check.clone())).to_json();
        assert!(
            !reply_text.contains(&token),
            "the reply carries no credential"
        );

        // Asking again by its id says the same.
        let same = ask(&trek, cx, |reply| tr::HostRequest::BotCheck {
            req: tr::BotCheckRequest {
                check_id: Some(check.check_id.clone()),
                ..Default::default()
            },
            reply,
        })
        .unwrap();
        assert_eq!(same.account, check.account);

        // Added by the check's id: the token isn't sent again.
        let added = ask(&trek, cx, |reply| tr::HostRequest::BotAdd {
            req: tr::BotAddRequest {
                check_id: check.check_id.clone(),
                remote_ids: vec![remote.id.clone()],
                name: String::new(),
                model: None,
                remote_id: None,
            },
            reply,
        })
        .unwrap();
        let row = added
            .bots
            .iter()
            .find(|b| b.platform == "telegram")
            .expect("the Telegram bot")
            .clone();
        assert_eq!(row.name, remote.name);
        assert_eq!(
            trek_core::bots::read_secret(&row.id).as_deref(),
            Some(token.as_str())
        );
        let file = std::fs::read_to_string(trek_core::paths::data_dir().join("bots/bots.json"))
            .unwrap_or_default();
        assert!(!file.contains(&token), "not in bots.json");
        // The check is used up.
        let used = ask(&trek, cx, |reply| tr::HostRequest::BotAdd {
            req: tr::BotAddRequest {
                check_id: check.check_id.clone(),
                remote_ids: vec![remote.id.clone()],
                name: String::new(),
                model: None,
                remote_id: None,
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(used.code, tr::ErrorCode::NotFound);

        // Its key gone from the keychain: the row says it needs one, and the phone gives it.
        let id = row.id.clone();
        trek.update(cx, |ws, _| {
            ws.bots.missing_keys.insert(id.clone());
        });
        let row = bots(&trek, cx)
            .bots
            .into_iter()
            .find(|b| b.id == id)
            .unwrap();
        assert_eq!(row.state, tr::BotState::NeedsKey);
        assert_eq!(row.words, "Needs its bot token from @BotFather");
        let fixed = ask(&trek, cx, |reply| tr::HostRequest::BotAction {
            req: tr::BotActionRequest::SetKey {
                bot_id: id.clone(),
                secret: tr::Secret::new(token.clone()),
            },
            reply,
        })
        .unwrap();
        let row = fixed.bots.into_iter().find(|b| b.id == id).unwrap();
        assert_ne!(row.state, tr::BotState::NeedsKey);
    });
}

#[test]
fn the_catalog_has_every_listed_server_with_its_categories_and_logos() {
    run(async |cx| {
        let trek = open(cx);
        let catalog = ask(&trek, cx, |reply| tr::HostRequest::ConnectionCatalog {
            reply,
        })
        .unwrap();
        assert_eq!(catalog.entries.len(), mcp_catalog::ENTRIES.len());
        assert!(catalog.entries.len() > 150);
        assert!(catalog.categories.iter().any(|c| c.name == "Microsoft 365"));
        assert!(
            catalog
                .categories
                .iter()
                .any(|c| c.name == "Google Workspace")
        );
        assert_eq!(catalog.featured.first().map(String::as_str), Some("linear"));
        for e in &catalog.entries {
            assert!(
                catalog.categories.iter().any(|c| c.key == e.category),
                "{}'s category is listed",
                e.id
            );
        }
        let outlook = catalog.entries.iter().find(|e| e.id == "outlook").unwrap();
        assert_eq!(outlook.access, tr::CatalogAccess::DeviceCode);
        let gmail = catalog.entries.iter().find(|e| e.id == "gmail").unwrap();
        assert!(matches!(
            &gmail.access,
            tr::CatalogAccess::OwnClient { vendor, has_client: false, steps, .. }
                if vendor == "google" && !steps.is_empty()
        ));
        // Colab's comes with the sign-in it uses, in words every iPhone app has, its logo and
        // what the user has to do.
        let colab = catalog
            .entries
            .iter()
            .find(|e| e.id == "googlecolab")
            .unwrap();
        assert_eq!(
            colab.access,
            tr::CatalogAccess::Cli {
                login: "Google in your browser".into()
            }
        );
        assert!(colab.logo.is_some() && colab.runtime.as_deref() == Some("uv"));
        assert!(
            colab
                .note
                .as_ref()
                .is_some_and(|n| n.contains("keep the page open"))
        );
        let brave = catalog.entries.iter().find(|e| e.id == "brave").unwrap();
        assert!(brave.asks.first().is_some_and(|a| a.secret && !a.optional));
        // The same logo the Mac draws, as a picture in its own colours.
        let with_logo = catalog
            .entries
            .iter()
            .find(|e| e.logo.is_some())
            .expect("a logo");
        let icon = ask_later(&trek, cx, |reply| tr::HostRequest::Icon {
            req: tr::IconRequest {
                integration: Some(with_logo.id.clone()),
                ..Default::default()
            },
            reply,
        })
        .await
        .unwrap();
        assert_eq!(Some(&icon.hash), with_logo.logo.as_ref());
        assert!(!icon.template);
        assert!(!icon.png.is_empty());
        // And a character for a bot.
        let pal = ask_later(&trek, cx, |reply| tr::HostRequest::Icon {
            req: tr::IconRequest {
                pal: Some(3),
                ..Default::default()
            },
            reply,
        })
        .await
        .unwrap();
        assert!(!pal.png.is_empty());
    });
}

#[test]
fn the_phone_adds_switches_and_removes_a_connection_its_key_in_the_keychain() {
    run(async |cx| {
        let trek = open(cx);
        // A key it asks for must be given.
        let missing = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::Add {
                entry_id: "brave".into(),
                values: vec![],
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(missing.code, tr::ErrorCode::BadRequest);
        assert_eq!(missing.message, "Fill in API key first.");

        let key = format!("phone-test-{}", "k".repeat(12));
        let _ = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::Add {
                entry_id: "brave".into(),
                values: vec![tr::Secret::new(key.clone())],
            },
            reply,
        })
        .unwrap();
        // Its key goes to the Keychain off the main thread, then it's added.
        trek.wait(cx, "brave to be added", |ws| {
            ws.settings
                .tools
                .mcp_servers
                .iter()
                .any(|s| s.name == "brave")
        })
        .await;
        let saved = trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.clone());
        let brave = saved.iter().find(|s| s.name == "brave").unwrap();
        assert!(brave.env.iter().all(|e| e.value.is_empty() && e.secret));
        assert_eq!(
            trek_core::settings::secrets::mcp_env("brave", "BRAVE_API_KEY").as_deref(),
            Some(key.as_str())
        );
        let settings_text =
            std::fs::read_to_string(trek_core::paths::data_dir().join("settings.json"))
                .unwrap_or_default();
        assert!(!settings_text.contains(&key), "not in the settings file");

        let list = connections(&trek, cx);
        let row = list.servers.iter().find(|s| s.name == "brave").unwrap();
        assert_eq!(row.entry.as_deref(), Some("brave"));
        assert_eq!(row.title, "Brave Search");
        assert!(!row.remote && row.on);

        // Twice is refused.
        let twice = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::Add {
                entry_id: "brave".into(),
                values: vec![tr::Secret::new(key.clone())],
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(twice.code, tr::ErrorCode::Conflict);

        // Another key in its place: the answer ("Saved") comes once it's kept.
        let other = format!("phone-test-{}", "o".repeat(12));
        ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::SetValues {
                name: "brave".into(),
                values: vec![tr::Secret::new(other.clone())],
            },
            reply,
        })
        .unwrap();
        assert_eq!(
            trek_core::settings::secrets::mcp_env("brave", "BRAVE_API_KEY").as_deref(),
            Some(other.as_str())
        );

        let off = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::SetOn {
                name: "brave".into(),
                on: false,
            },
            reply,
        })
        .unwrap();
        assert!(!off.servers.iter().find(|s| s.name == "brave").unwrap().on);

        let gone = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::Remove {
                name: "brave".into(),
            },
            reply,
        })
        .unwrap();
        assert!(gone.servers.iter().all(|s| s.name != "brave"));
        assert_eq!(
            trek_core::settings::secrets::mcp_env("brave", "BRAVE_API_KEY"),
            None,
            "its key went with it"
        );
    });
}

#[test]
fn rows_say_what_the_page_says_and_a_code_sign_in_shows_its_code() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            for id in ["linear", "notion", "outlook"] {
                let mut server = mcp_catalog::by_id(id).unwrap().server();
                // As its check below leaves it.
                server.unsigned = id == "notion";
                ws.settings.tools.mcp_servers.push(server);
            }
            ws.mcp_checks
                .insert("linear".into(), McpCheck::Works(vec!["list_issues".into()]));
            ws.mcp_checks.insert(
                "notion".into(),
                McpCheck::NeedsSignIn("Not signed in yet.".into()),
            );
            ws.mcp_sign_ins.insert(
                "outlook".into(),
                McpSignIn::Code {
                    id: 1,
                    url: "https://microsoft.com/devicelogin".into(),
                    code: "ABCD1234".into(),
                },
            );
            ws.save_settings(cx);
        });
        let list = connections(&trek, cx);
        let row = |name: &str| {
            list.servers
                .iter()
                .find(|s| s.name == name)
                .unwrap()
                .clone()
        };
        let linear = row("linear");
        assert_eq!(linear.state, tr::ConnectionState::Connected);
        assert_eq!(linear.words, "Connected");
        assert!(linear.remote);
        let notion = row("notion");
        assert_eq!(notion.state, tr::ConnectionState::NeedsSignIn);
        assert_eq!(notion.words, "Not signed in yet");
        assert_eq!(notion.next, tr::ConnectionStep::SignIn);
        let outlook = row("outlook");
        assert_eq!(outlook.state, tr::ConnectionState::SigningIn);
        assert_eq!(outlook.words, "Enter the code ABCD1234");
        assert_eq!(outlook.next, tr::ConnectionStep::Cancel);
        assert_eq!(
            outlook.sign_in,
            Some(tr::SignInStep {
                url: "https://microsoft.com/devicelogin".into(),
                code: Some("ABCD1234".into()),
            })
        );
        // Cancel from the phone puts it away.
        let after = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::CancelSignIn {
                name: "outlook".into(),
            },
            reply,
        })
        .unwrap();
        assert!(
            after
                .servers
                .iter()
                .find(|s| s.name == "outlook")
                .unwrap()
                .sign_in
                .is_none()
        );

        // A Google client from the phone: its ID in the settings, its secret in the Keychain.
        // (Nothing here reaches Google: its addresses lead nowhere.)
        trek_agents::stand_in::google(Some("http://127.0.0.1:9"));
        let secret = format!("phone-client-{}", "s".repeat(10));
        let _ = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::SetClient {
                vendor: "google".into(),
                entry_id: "gmail".into(),
                client_id: "client-id.apps.example".into(),
                client_secret: tr::Secret::new(secret.clone()),
            },
            reply,
        })
        .unwrap();
        trek.wait(cx, "the client to be kept", |ws| {
            ws.settings.tools.oauth_client("google").is_some()
        })
        .await;
        trek.wait(cx, "gmail to be added", |ws| {
            ws.settings
                .tools
                .mcp_servers
                .iter()
                .any(|s| s.name == "gmail")
        })
        .await;
        let kept = trek_core::settings::secrets::oauth_client_secret("google");
        assert_eq!(kept.as_deref(), Some(secret.as_str()));
        // A client for the wrong vendor is refused.
        let wrong = ask(&trek, cx, |reply| tr::HostRequest::ConnectionAction {
            req: tr::ConnectionActionRequest::SetClient {
                vendor: "microsoft".into(),
                entry_id: "gmail".into(),
                client_id: "x".into(),
                client_secret: tr::Secret::default(),
            },
            reply,
        })
        .unwrap_err();
        assert_eq!(wrong.code, tr::ErrorCode::BadRequest);
    });
}

/// `bot_send`, as a phone asks for it.
fn write_to(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    bot: &str,
    conversation: Option<&str>,
    text: &str,
) -> tr::HostResult<Option<String>> {
    let req = tr::BotSendRequest {
        bot_id: bot.into(),
        conversation: conversation.map(str::to_string),
        text: text.into(),
    };
    ask(trek, cx, |reply| tr::HostRequest::BotSend { req, reply }).map(|(thread, _)| thread)
}

fn chat(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    req: tr::BotChatRequest,
) -> tr::HostResult<tr::BotChat> {
    ask(trek, cx, |reply| tr::HostRequest::BotChat { req, reply })
}

fn seen(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    req: tr::BotSeenRequest,
) -> tr::HostResult<()> {
    ask(trek, cx, |reply| tr::HostRequest::BotSeen { req, reply })
}

fn glance(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, id: &str) -> tr::BotGlance {
    let all = bots(trek, cx).bots;
    all.into_iter().find(|b| b.id == id).unwrap().glance
}

#[test]
fn a_treks_bots_chat_is_one_thread_and_its_row_says_what_came_of_it() {
    run(async |cx| {
        let trek = open(cx);
        let made = ask(&trek, cx, |reply| tr::HostRequest::BotHire {
            req: tr::BotHireRequest {
                name: "Quill".into(),
                instructions: "Keep the README current.".into(),
                schedule: "daily 09:00".into(),
                routine: "Look for what changed.".into(),
                pal: Some(8),
                ..Default::default()
            },
            reply,
        })
        .unwrap();
        let id = made.bots[0].id.clone();
        let new = made.bots[0].glance.clone();
        assert_eq!((new.last, new.thread_id, new.unread), (None, None, 0));
        assert_eq!(new.schedule.as_deref(), Some("every day at 09:00"));
        assert!(new.next_run.is_some() && new.doing.is_none());
        assert_eq!(new.look.map(|l| l.mood).as_deref(), Some("idle"));

        // Nothing to send, and too much of it: neither starts anything.
        for text in [" ".to_string(), "x".repeat(40_000)] {
            let no = write_to(&trek, cx, &id, None, &text).unwrap_err();
            assert_eq!(no.code, tr::ErrorCode::BadRequest);
        }
        let thread = write_to(&trek, cx, &id, None, "mock:say **All** current.")
            .unwrap()
            .expect("its thread");
        let done = thread.clone();
        trek.wait(cx, "Quill to answer", move |ws| {
            ws.thread_state(&done) == ThreadState::Finished
        })
        .await;
        let row = glance(&trek, cx, &id);
        let last = row.last.expect("its answer");
        assert_eq!((last.text.as_str(), last.mine), ("All current.", false));
        assert_eq!(last.name, None);
        assert_eq!(row.unread, 1);
        assert_eq!(row.thread_id.as_deref(), Some(thread.as_str()));
        assert_eq!(row.about_thread_id, None);
        assert_eq!(row.look.map(|l| l.mood).as_deref(), Some("happy"));

        let looked = tr::BotSeenRequest {
            bot_id: id.clone(),
            ..Default::default()
        };
        seen(&trek, cx, looked).unwrap();
        assert_eq!(glance(&trek, cx, &id).unread, 0);
        // It goes on in the same thread.
        let again = write_to(&trek, cx, &id, None, "mock:say Still.").unwrap();
        assert_eq!(again.as_deref(), Some(thread.as_str()));
        let asked = tr::BotChatRequest {
            bot_id: id.clone(),
            ..Default::default()
        };
        let no = chat(&trek, cx, asked).unwrap_err();
        assert_eq!(no.code, tr::ErrorCode::BadRequest);

        // How each of its tasks ended is on its page.
        for (says, words, failed) in [
            ("mock:say Still.", Some("Still."), false),
            ("mock:turned-down", None, true),
        ] {
            if failed {
                write_to(&trek, cx, &id, None, says).unwrap();
            }
            let (ended, want) = (thread.clone(), failed);
            trek.wait(cx, "the turn to end", move |ws| {
                let state = ws.thread_state(&ended);
                state != ThreadState::Working && (state == ThreadState::Failed) == want
            })
            .await;
            let page = ask(&trek, cx, |reply| tr::HostRequest::BotPage {
                bot_id: id.clone(),
                reply,
            })
            .unwrap();
            let task = &page.threads[0];
            assert_eq!((task.thread_id.as_str(), task.failed), (&*thread, failed));
            let said = task.words.as_deref().expect("how it ended");
            assert!(
                !said.contains('\n') && words.is_none_or(|w| w == said),
                "{said}"
            );
        }

        trek.update(cx, |ws, cx| ws.bot_memory_add(&id, "Short lists", cx));
        let page = ask(&trek, cx, |reply| tr::HostRequest::BotPage {
            bot_id: id.clone(),
            reply,
        })
        .unwrap();
        assert_eq!(page.instructions, "Keep the README current.");
        assert_eq!(page.routine, "Look for what changed.");
        assert_eq!(page.schedule.as_deref(), Some("every day at 09:00"));
        assert_eq!(page.threads.len(), 1);
        assert!(page.did.iter().any(|d| d.text == "Started a conversation"));
        assert_eq!(page.memory[0].text, "Short lists");
        let may = page.may.expect("what it may do");
        assert_eq!(may.level, "Supervised");
        assert!(may.uses.is_empty() && may.starts.is_empty());
    });
}

/// A person's id on Telegram, which is also their chat's.
const ANA: i64 = 424_242_424;

#[test]
fn a_chat_apps_bot_is_read_in_pages_and_only_written_to_by_name() {
    run(async |cx| {
        let trek = open(cx);
        let tg = fake::Telegram::default();
        let token = fake::telegram_token();
        let id = trek.update(cx, |ws, cx| {
            ws.bots_stand_in(Platform::Telegram, tg.arc());
            ws.bot_add(Platform::Telegram, &token, None, None, "Helper", None, cx)
                .unwrap()
        });
        let look = |conversation: Option<&str>, before: Option<&str>, limit| tr::BotChatRequest {
            bot_id: id.clone(),
            conversation: conversation.map(str::to_string),
            before: before.map(str::to_string),
            limit,
        };
        // Nobody wrote yet, so there's nobody to write to.
        let empty = chat(&trek, cx, look(None, None, None)).unwrap();
        assert!(empty.messages.is_empty() && empty.cant_send.is_some());

        let long = "語".repeat(6000);
        for (who, name, text) in [
            (ANA, "Ana", "one"),
            (ANA, "Ana", "two"),
            (ANA, "Ana", long.as_str()),
            (ANA + 1, "Ben", "hello"),
        ] {
            tg.says(who, name, text);
        }
        let bot = id.clone();
        trek.wait(cx, "the four messages", move |ws| {
            ws.bots.log(&bot).is_some_and(|l| {
                let from = |who: i64| l.conversation(&who.to_string()).len();
                from(ANA) == 3 && from(ANA + 1) == 1
            })
        })
        .await;
        // Only people have written, so the last words are one of theirs, by name.
        let last = glance(&trek, cx, &id).last.unwrap();
        assert!(matches!(last.name.as_deref(), Some("Ana" | "Ben")) && !last.mine);
        let first = chat(&trek, cx, look(None, None, None)).unwrap();
        assert_eq!(first.conversations.len(), 2);
        let ana = (first.conversations.iter())
            .find(|c| c.title == "Ana")
            .unwrap();
        assert!(ana.waits);
        let ana = ana.id.clone();

        // The newest page, then what's before it. A long text is cut between characters.
        let page = chat(&trek, cx, look(Some(&ana), None, Some(2))).unwrap();
        assert!(page.more && page.messages.len() == 2);
        assert_eq!(page.messages[0].text, "two");
        let cut = &page.messages[1];
        assert!(cut.cut && cut.text.len() <= 16 << 10 && long.starts_with(&cut.text));
        assert_eq!(
            (cut.from, cut.name.as_deref()),
            (tr::BotWriter::Person, Some("Ana"))
        );
        let before = page.messages[0].id.clone();
        let page = chat(&trek, cx, look(Some(&ana), Some(&before), Some(2))).unwrap();
        assert!(!page.more);
        let texts: Vec<&str> = page.messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["one"]);

        // Neither the credential nor a person's id goes to a phone.
        let list = tr::ServerMessage::Bots(bots(&trek, cx));
        let page = ask(&trek, cx, |reply| tr::HostRequest::BotPage {
            bot_id: id.clone(),
            reply,
        });
        for said in [
            list,
            tr::ServerMessage::BotChat(first),
            tr::ServerMessage::BotPage(page.unwrap()),
        ] {
            let said = tr::ServerEnvelope::push(said).to_json();
            assert!(!said.contains(&token) && !said.contains(&fake::secret_run()));
            assert!(!said.contains(&ANA.to_string()), "{said}");
        }

        // With no chat named it goes to nobody, nor with one a phone made up.
        let no = write_to(&trek, cx, &id, None, "surprise").unwrap_err();
        assert_eq!(no.code, tr::ErrorCode::BadRequest);
        let no = write_to(&trek, cx, &id, Some(&ANA.to_string()), "surprise").unwrap_err();
        assert_eq!(no.code, tr::ErrorCode::NotFound);
        write_to(&trek, cx, &id, Some(&ana), "Hi Ana").unwrap();
        let sent = tg.clone();
        trek.wait_until(cx, "the message to go", move |_, _| {
            (sent.sent().iter()).any(|o| o.text == "Hi Ana" && o.chat == ANA.to_string())
        })
        .await;
        assert!(tg.sent().iter().all(|o| !o.text.contains("surprise")));

        // Seen is one chat's: Ben still waits.
        let looked = tr::BotSeenRequest {
            bot_id: id.clone(),
            conversation: Some(ana.clone()),
            taken: vec![],
        };
        seen(&trek, cx, looked).unwrap();
        let now = chat(&trek, cx, look(Some(&ana), None, None)).unwrap();
        let waits = |who: &str| now.conversations.iter().any(|c| c.title == who && c.waits);
        assert!(!waits("Ana") && waits("Ben"));
        assert_eq!(
            glance(&trek, cx, &id).doing.as_deref(),
            Some("Ben is waiting for a reply")
        );
    });
}

#[test]
fn words_that_didnt_go_wait_until_the_phone_says_it_has_them() {
    run(async |cx| {
        let trek = open(cx);
        let tg = fake::Telegram::default();
        let id = trek.update(cx, |ws, cx| {
            ws.bots_stand_in(Platform::Telegram, tg.arc());
            let token = fake::telegram_token();
            ws.bot_add(Platform::Telegram, &token, None, None, "Helper", None, cx)
                .unwrap()
        });
        tg.says(ANA, "Ana", "hello");
        tg.says(ANA + 1, "Ben", "hello");
        let bot = id.clone();
        trek.wait(cx, "both to have written", move |ws| {
            (ws.bots.log(&bot)).is_some_and(|l| l.conversations().len() == 2)
        })
        .await;
        let open_chat = |conversation: Option<String>| tr::BotChatRequest {
            bot_id: id.clone(),
            conversation,
            ..Default::default()
        };
        let all = chat(&trek, cx, open_chat(None)).unwrap().conversations;
        let who = |name: &str| all.iter().find(|c| c.title == name).unwrap().id.clone();
        let (ana, ben) = (who("Ana"), who("Ben"));

        tg.set_down(true);
        for (nth, text) in ["Are you there?", "And now?"].into_iter().enumerate() {
            write_to(&trek, cx, &id, Some(&ana), text).unwrap();
            let bot = id.clone();
            trek.wait(cx, "the send to fail", move |ws| {
                (ws.bots.phone_unsent.get(&bot)).is_some_and(|u| u.len() == nth + 1)
            })
            .await;
        }
        let kept = chat(&trek, cx, open_chat(Some(ana.clone())))
            .unwrap()
            .unsent;
        assert_eq!(kept[0].text, "Are you there?");
        assert_eq!(kept[1].text, "And now?");
        assert!(!kept[0].why.is_empty());
        // Not offered in someone else's chat, nor put in the composer here.
        let other = chat(&trek, cx, open_chat(Some(ben))).unwrap();
        assert!(other.unsent.is_empty());
        assert!(trek.read(cx, |ws, _| ws.bots.unsent.is_empty()));

        // Looking drops nothing; only the one the phone names goes, asked once or twice.
        let first = kept[0].id.clone();
        for taken in [vec![], vec![first.clone()], vec![first]] {
            let left = 2 - taken.len();
            let req = tr::BotSeenRequest {
                bot_id: id.clone(),
                conversation: Some(ana.clone()),
                taken,
            };
            seen(&trek, cx, req).unwrap();
            let now = chat(&trek, cx, open_chat(Some(ana.clone()))).unwrap();
            assert_eq!(now.unsent, kept[2 - left..]);
        }

        // Paused, it's refused at once and nothing is kept.
        ask(&trek, cx, |reply| tr::HostRequest::BotAction {
            req: tr::BotActionRequest::Pause { bot_id: id.clone() },
            reply,
        })
        .unwrap();
        let no = write_to(&trek, cx, &id, Some(&ana), "Hello?").unwrap_err();
        assert_eq!(no.code, tr::ErrorCode::Conflict);
        let now = chat(&trek, cx, open_chat(Some(ana))).unwrap();
        assert_eq!(now.unsent.len(), 1);
        assert!(now.cant_send.is_some());
    });
}

#[test]
fn a_chat_full_of_words_that_didnt_go_holds_up_no_other_chat() {
    run(async |cx| {
        let trek = open(cx);
        let tg = fake::Telegram::default();
        let id = trek.update(cx, |ws, cx| {
            ws.bots_stand_in(Platform::Telegram, tg.arc());
            let token = fake::telegram_token();
            ws.bot_add(Platform::Telegram, &token, None, None, "Helper", None, cx)
                .unwrap()
        });
        tg.says(ANA, "Ana", "hello");
        tg.says(ANA + 1, "Ben", "hello");
        let bot = id.clone();
        trek.wait(cx, "both to have written", move |ws| {
            (ws.bots.log(&bot)).is_some_and(|l| l.conversations().len() == 2)
        })
        .await;
        trek.update(cx, |ws, _| {
            let kept = (0..8).map(|n| Unsent {
                id: format!("u{n}"),
                conversation: Some(ANA.to_string()),
                text: "Are you there?".into(),
                why: "It took too long to answer".into(),
                at: n,
            });
            ws.bots.phone_unsent.insert(id.clone(), kept.collect());
        });
        let open_chat = |conversation: Option<String>| tr::BotChatRequest {
            bot_id: id.clone(),
            conversation,
            ..Default::default()
        };
        let all = chat(&trek, cx, open_chat(None)).unwrap().conversations;
        let who = |name: &str| all.iter().find(|c| c.title == name).unwrap().id.clone();
        let (ana, ben) = (who("Ana"), who("Ben"));

        // Ana's chat is full, and shows every one that has to go first.
        let no = write_to(&trek, cx, &id, Some(&ana), "Hello?").unwrap_err();
        assert_eq!(no.code, tr::ErrorCode::Conflict);
        let full = chat(&trek, cx, open_chat(Some(ana.clone()))).unwrap();
        assert_eq!(full.unsent.len(), 8);
        // Ben's shows none, and takes a message.
        let clear = chat(&trek, cx, open_chat(Some(ben.clone()))).unwrap();
        assert!(clear.unsent.is_empty());
        write_to(&trek, cx, &id, Some(&ben), "Hi Ben").unwrap();
        // One taken, and Ana's takes one again.
        let taken = tr::BotSeenRequest {
            bot_id: id.clone(),
            conversation: Some(ana.clone()),
            taken: vec!["u0".into()],
        };
        seen(&trek, cx, taken).unwrap();
        write_to(&trek, cx, &id, Some(&ana), "Hello?").unwrap();
    });
}
