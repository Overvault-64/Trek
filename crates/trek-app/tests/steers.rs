//! What the user sends while an agent waits on something: read within seconds, with what it waited
//! on still going, or said to be in the way, with Send now (`workspace::steers`).

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use std::time::Duration;
use trek_agents::{AgentEvent, ClaudeReplay, Command, STEER_GRACE};
use trek_app::workspace::Workspace;
use trek_core::store::{Item, ToolStatus};
use trek_core::{AgentId, RunState};
use trek_remote as tr;

/// A thread on screen whose agent is on a call, `prompt`'s.
async fn waiting_on(trek: &Trek, cx: &mut TestAppContext, prompt: &str) -> String {
    let id = trek.send(cx, prompt);
    let tid = id.clone();
    trek.wait(cx, "a call to run", move |ws| {
        call(ws, &tid).is_some_and(|(status, _)| status == ToolStatus::Running)
    })
    .await;
    id
}

/// The first call in `id`'s transcript: how it stands, and what it gave.
fn call(ws: &Workspace, id: &str) -> Option<(ToolStatus, String)> {
    ws.live.get(id)?.items.iter().find_map(|i| match i {
        Item::Tool { status, output, .. } => Some((*status, output.clone())),
        _ => None,
    })
}

/// The mock's `gh run watch` still runs in the turn.
fn watching(ws: &Workspace, id: &str) -> bool {
    ws.live.get(id).is_some_and(|l| {
        l.items.iter().any(|i| {
            matches!(i, Item::Tool { detail, status: ToolStatus::Running, .. }
                if detail.starts_with("gh run watch"))
        })
    })
}

fn heard(ws: &Workspace, id: &str, text: &str) -> bool {
    let items = &ws.live[id].items;
    let Some(asked) = items
        .iter()
        .position(|i| matches!(i, Item::User { text: t, .. } if t == text))
    else {
        return false;
    };
    items
        .iter()
        .skip(asked)
        .any(|i| matches!(i, Item::Assistant { .. }))
}

fn says(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    trek.read(cx, |ws, _| {
        ws.steers(id).into_iter().map(|s| s.says).collect()
    })
}

/// Let `time` pass on the app's clock.
fn pass(cx: &mut TestAppContext, time: Duration) {
    cx.background_executor.advance_clock(time);
    cx.run_until_parked();
}

#[test]
fn a_message_is_read_while_the_command_it_waited_behind_goes_on() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s").await;
        trek.send(cx, "what is 2+3?");
        // A step that's about to end by itself is let.
        pass(cx, STEER_GRACE - Duration::from_millis(100));
        trek.read(cx, |ws, _| {
            assert_eq!(call(ws, &id).unwrap().0, ToolStatus::Running);
            assert!(ws.steers(&id).is_empty(), "nothing to say yet");
        });
        pass(cx, Duration::from_millis(200));
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.read(cx, |ws, _| {
            assert!(heard(ws, &id, "what is 2+3?"));
            let (status, output) = call(ws, &id).unwrap();
            assert_eq!(status, ToolStatus::Done, "{output}");
            let running: Vec<&str> = (ws.live[&id].background.iter())
                .map(|b| b.task.title.as_str())
                .collect();
            assert_eq!(running, ["gh run watch 4711 --exit-status"]);
            assert!(ws.steers(&id).is_empty());
        });
    });
}

#[test]
fn the_button_sends_what_is_written_during_a_turn_and_stops_it_otherwise() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s").await;
        trek.render(cx);
        assert!(trek.visible(cx, "stop") && !trek.visible(cx, "send"));
        trek.type_text(cx, "what is 2+3?");
        trek.render(cx);
        assert!(trek.visible(cx, "send") && !trek.visible(cx, "stop"));
        // It does what Enter does: the message goes, and the turn goes on.
        trek.click(cx, "send");
        assert!(
            (trek.items(cx, &id).iter())
                .any(|i| matches!(i, Item::User { text, .. } if text == "what is 2+3?"))
        );
        trek.read(cx, |ws, _| {
            assert_eq!(call(ws, &id).unwrap().0, ToolStatus::Running);
        });
        trek.render(cx);
        assert!(trek.visible(cx, "stop") && !trek.visible(cx, "send"));
    });
}

/// The agent is changed under a message that waits: its turn is cut, and with it goes the row
/// (nothing reads the message now, and a later turn isn't told the user has written).
#[test]
fn a_waiting_message_s_row_goes_when_its_agent_is_changed() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        pass(cx, STEER_GRACE);
        assert_eq!(says(&trek, cx, &id).len(), 1);
        trek.read(cx, |ws, _| {
            assert!(ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
        trek.update(cx, |ws, cx| {
            let prefs = trek_app::workspace::Prefs {
                agent: AgentId::Acp("cursor".into()),
                model: None,
                ..ws.prefs_in(&trek_app::workspace::Scope::Main)
            };
            ws.set_prefs_in(&trek_app::workspace::Scope::Main, prefs, cx);
        });
        pass(cx, Duration::from_secs(2));
        assert!(says(&trek, cx, &id).is_empty());
        assert!(!trek.visible(cx, ("steer-row", 0usize)));
        trek.read(cx, |ws, _| {
            let ipc = ws.ipc.as_ref().expect("Trek's own tools");
            assert!(!ipc.user_has_written(&id), "a wait would still end for it");
        });
    });
}

/// Its turn gone and another begun before Trek has looked again: the message isn't shown in the
/// new one, and that one isn't asked to make way for it.
#[test]
fn a_message_isnt_carried_into_a_turn_that_begins_at_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        pass(cx, STEER_GRACE);
        assert_eq!(says(&trek, cx, &id).len(), 1);
        let (tx, asked) = async_channel::unbounded();
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.turn_started = Some(std::time::Instant::now());
            live.commands = Some(tx);
        });
        assert!(says(&trek, cx, &id).is_empty());
        pass(cx, Duration::from_secs(3));
        assert!(says(&trek, cx, &id).is_empty());
        assert!(!trek.visible(cx, ("steer-row", 0usize)));
        assert!(
            !std::iter::from_fn(|| asked.try_recv().ok()).any(|c| matches!(c, Command::MakeWay)),
            "the new turn was asked to make way"
        );
    });
}

/// A turn that begins drops the last one's signal there and then, before Trek has looked again:
/// one of its waits mustn't end for a message of the old turn.
#[test]
fn a_turn_that_begins_drops_the_last_ones_signal_at_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        trek.read(cx, |ws, _| {
            assert!(ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
        // The turn is gone with nothing said, and the next message begins one.
        trek.update(cx, |ws, _| {
            ws.live.get_mut(&id).unwrap().turn_started = None
        });
        trek.send(cx, "go on");
        trek.read(cx, |ws, _| {
            assert!(!ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
    });
}

/// A call that waits for the user's yes isn't asked to make way: moved to the background, it
/// could go on without it.
#[test]
fn nothing_is_asked_to_make_way_while_the_user_is_asked_something() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let (tx, asked) = async_channel::unbounded();
        // The agent's own stays open, or its session ends with it.
        let _agent = trek.update(cx, |ws, _| {
            ws.live.get_mut(&id).unwrap().commands.replace(tx)
        });
        let made_way =
            || std::iter::from_fn(|| asked.try_recv().ok()).any(|c| matches!(c, Command::MakeWay));
        trek.send(cx, "what is 2+3?");
        let card = AgentEvent::PermissionRequest {
            request_id: "ask-1".into(),
            title: "Run command".into(),
            detail: "rm -rf build".into(),
            prompt: None,
            call: None,
        };
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![card], cx));
        pass(cx, STEER_GRACE);
        pass(cx, Duration::from_secs(3));
        assert!(!made_way(), "a card was up");
        // Once it's answered, it is.
        let answered = AgentEvent::PermissionResolved {
            request_id: "ask-1".into(),
        };
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![answered], cx));
        pass(cx, Duration::from_secs(2));
        assert!(made_way());
    });
}

#[test]
fn what_cant_be_left_running_is_named_and_send_now_stops_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        pass(cx, STEER_GRACE);
        pass(cx, Duration::from_secs(5));
        let waits = "Waiting for linear wait_for_issue TRAIL-12 to finish";
        assert_eq!(says(&trek, cx, &id), [waits]);
        assert!(trek.visible(cx, ("steer-row", 0usize)));
        // The iPhone and the web remote are told the same.
        let row = row(&trek, cx, &id);
        assert_eq!(
            row.steers,
            [tr::Steer {
                text: "use the staging key instead".into(),
                says: waits.into(),
                send_now: true,
                ..Default::default()
            }]
        );
        assert!(row.queued.is_empty(), "it isn't held back: it's been sent");

        trek.click(cx, ("steer-now", 0usize));
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.read(cx, |ws, _| {
            assert!(heard(ws, &id, "use the staging key instead"));
            let (status, output) = call(ws, &id).unwrap();
            assert_eq!(status, ToolStatus::Interrupted);
            assert_eq!(output, trek_agents::STOPPED_TO_READ);
            // The turn went on with it: nothing was interrupted, and it wasn't sent twice.
            let items = &ws.live[&id].items;
            assert!(
                !items
                    .iter()
                    .any(|i| matches!(i, Item::Notice { text } if text == "Interrupted"))
            );
            let sent = items.iter().filter(|i| matches!(i, Item::User { .. }));
            assert_eq!(sent.count(), 2);
        });
    });
}

#[test]
fn the_phone_has_a_message_read_now_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "stop at the first failure");
        pass(cx, STEER_GRACE);
        let now = |text: &str| tr::QueueActionRequest {
            thread_id: id.clone(),
            index: 0,
            reset: false,
            text: text.into(),
            action: tr::QueueAction::ReadNow,
        };
        let err = act(&trek, cx, now("something else")).unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::Conflict);
        assert_eq!(act(&trek, cx, now("stop at the first failure")), Ok(None));
        trek.wait_done(cx, &id, RunState::Idle).await;
        let err = act(&trek, cx, now("stop at the first failure")).unwrap_err();
        assert_eq!(err.message, "It's been read already.");
    });
}

#[test]
fn send_now_pressed_again_asks_the_agent_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let (tx, asked) = async_channel::unbounded();
        // The agent's own stays open, or its session ends with it.
        let _agent = trek.update(cx, |ws, _| {
            ws.live.get_mut(&id).unwrap().commands.replace(tx)
        });
        trek.send(cx, "stop at the first failure");
        pass(cx, STEER_GRACE);
        for _ in 0..2 {
            trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap();
        }
        let presses = std::iter::from_fn(|| asked.try_recv().ok())
            .filter(|c| matches!(c, Command::ReadNow))
            .count();
        assert_eq!(presses, 1);
        // With nobody there to take it, that's said, and it can be pressed again.
        drop(asked);
        pass(cx, Duration::from_secs(11));
        let err = trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap_err();
        assert!(err.contains("Send it again"), "{err}");
        assert!(row(&trek, cx, &id).steers[0].send_now);
    });
}

/// A message held behind git work hasn't reached the agent: no wait of Trek's ends for it yet.
#[test]
fn a_message_held_behind_git_work_isnt_told_of_until_it_goes() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.update(cx, |ws, _| ws.live.get_mut(&id).unwrap().stall_git(false));
        trek.send(cx, "use the staging key instead");
        trek.read(cx, |ws, _| {
            assert!(!ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
        trek.update(cx, |ws, cx| ws.end_stalled_git(&id, cx));
        trek.read(cx, |ws, _| {
            assert!(ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
    });
}

/// A thread deleted under a message that waits takes the news of it along: brought back or not,
/// no wait of a later turn ends for it.
#[test]
fn a_deleted_thread_leaves_no_message_waiting() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        trek.read(cx, |ws, _| {
            assert!(ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
        trek.update(cx, |ws, cx| ws.delete_thread(&id, cx));
        trek.read(cx, |ws, _| {
            assert!(!ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
    });
}

#[test]
fn a_message_that_waited_says_it_was_read_and_stop_takes_its_row_away() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "one");
        pass(cx, Duration::from_secs(1));
        trek.send(cx, "one and two");
        pass(cx, Duration::from_secs(1));
        assert_eq!(
            says(&trek, cx, &id).len(),
            1,
            "the second has a second left"
        );
        pass(cx, Duration::from_secs(1));
        assert_eq!(says(&trek, cx, &id).len(), 2);
        // Read in its own time, whatever the order, and by the words the agent was given.
        let read = |trek: &Trek, cx: &mut TestAppContext, text: &str| {
            trek.update(cx, |ws, cx| {
                ws.apply_events(&id, vec![AgentEvent::Read(text.into())], cx)
            })
        };
        read(&trek, cx, "one and two");
        let waits = "Waiting for linear wait_for_issue TRAIL-12 to finish";
        assert_eq!(says(&trek, cx, &id), [waits, "Read"]);
        pass(cx, Duration::from_secs(4));
        assert_eq!(says(&trek, cx, &id), [waits]);
        // An agent's words that aren't the user's change nothing.
        read(&trek, cx, "three");
        assert_eq!(says(&trek, cx, &id), [waits]);

        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(says(&trek, cx, &id).is_empty());
        assert!(!trek.visible(cx, ("steer-row", 0usize)));
    });
}

/// A thread of Claude Code's: fed its lines (as 2.1.354 writes them, cut to what's read), with what
/// Trek sends it caught.
struct Claude {
    id: String,
    lines: ClaudeReplay,
    sent: async_channel::Receiver<Command>,
}

impl Claude {
    /// Between turns, with a session that's been spoken to.
    fn new(trek: &Trek, cx: &mut TestAppContext) -> Self {
        let id = trek.quiet_thread(cx);
        let (tx, sent) = async_channel::unbounded();
        trek.update(cx, |ws, _| {
            ws.live.entry(id.clone()).or_default().commands = Some(tx)
        });
        let mut claude = Claude {
            id,
            lines: ClaudeReplay::default(),
            sent,
        };
        let first = claude.lines.prompt("Send one out.");
        for line in [state(&first, "started"), init(), done("STARTED")] {
            claude.lines.line(&line);
        }
        claude
    }

    fn says(
        &mut self,
        trek: &Trek,
        cx: &mut TestAppContext,
        lines: impl IntoIterator<Item = Value>,
    ) {
        for line in lines {
            let events = self.lines.line(&line);
            trek.update(cx, |ws, cx| ws.apply_events(&self.id, events, cx));
        }
    }

    /// What Trek has sent since the last look.
    fn sent(&self) -> Vec<Command> {
        std::iter::from_fn(|| self.sent.try_recv().ok()).collect()
    }

    /// The user writes: the uuid it went to Claude with, once.
    fn hears(&mut self, trek: &Trek, cx: &mut TestAppContext, text: &str) -> String {
        trek.send(cx, text);
        let mut prompts = self.sent().into_iter().filter_map(|c| match c {
            Command::Prompt { text, .. } => Some(text),
            _ => None,
        });
        let uuid = self
            .lines
            .prompt(&prompts.next().expect("it's sent at once"));
        assert_eq!(prompts.next(), None, "sent twice");
        uuid
    }
}

fn init() -> Value {
    json!({"type":"system","subtype":"init","session_id":"s","model":"claude-haiku-4-5"})
}

fn state(uuid: &str, state: &str) -> Value {
    json!({"type":"command_lifecycle","command_uuid":uuid,"state":state,"session_id":"s"})
}

fn echo(uuid: &str, text: &str) -> Value {
    json!({"type":"user","message":{"role":"user","content":[{"type":"text","text":text}]},"session_id":"s","parent_tool_use_id":null,"uuid":uuid,"isReplay":true})
}

fn runs(id: &str, command: &str) -> Value {
    json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":id,"name":"Bash","input":{"command":command}}]}})
}

fn ran(id: &str) -> Value {
    json!({"type":"user","parent_tool_use_id":null,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":id,"content":"(Bash completed with no output)","is_error":false}]}})
}

fn answers(text: &str) -> Value {
    json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"text","text":text}]}})
}

fn done(text: &str) -> Value {
    json!({"type":"result","subtype":"success","is_error":false,"result":text,"session_id":"s"})
}

/// Claude Code begins a turn by itself when a sub-agent of its own writes or reports back, a
/// background command ends or a prompt it scheduled comes due. What the user sends into it is
/// waited for and read as in any turn, from its first moment, when there's no output yet.
#[test]
fn a_message_in_a_turn_the_agent_began_itself_is_read_as_in_any_other() {
    run(async |cx| {
        let trek = open(cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        claude.says(&trek, cx, [init()]);
        trek.read(cx, |ws, _| assert!(ws.turn_running(&id), "it's at work"));
        let text = "Also say what 2+3 is.";
        let uuid = claude.hears(&trek, cx, text);
        claude.says(
            &trek,
            cx,
            [state(&uuid, "queued"), runs("toolu_1", "sleep 12")],
        );
        pass(cx, STEER_GRACE);
        assert_eq!(says(&trek, cx, &id), ["Waiting for sleep 12 to finish"]);
        let asked = claude.sent();
        assert!(
            asked.iter().any(|c| matches!(c, Command::MakeWay)),
            "the step wasn't asked to make way: {asked:?}"
        );
        assert!(row(&trek, cx, &id).steers[0].send_now);
        trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap();
        let asked = claude.sent();
        assert!(
            asked.iter().any(|c| matches!(c, Command::ReadNow)),
            "{asked:?}"
        );

        let read = [
            ran("toolu_1"),
            echo(&uuid, text),
            state(&uuid, "started"),
            runs("toolu_2", "cargo build"),
        ];
        claude.says(&trek, cx, read);
        assert_eq!(says(&trek, cx, &id), ["Read"]);
        assert!(!row(&trek, cx, &id).steers[0].send_now);
        // The phone may still show the button, and so may the desktop for a moment.
        claude.sent();
        let now = tr::QueueActionRequest {
            thread_id: id.clone(),
            index: 0,
            reset: false,
            text: text.into(),
            action: tr::QueueAction::ReadNow,
        };
        let err = act(&trek, cx, now).unwrap_err();
        assert_eq!(err.message, "It's been read already.");
        let err = trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap_err();
        assert_eq!(err, "It's been read already.");
        pass(cx, Duration::from_secs(4));
        assert!(says(&trek, cx, &id).is_empty(), "gone, the turn still on");
        trek.read(cx, |ws, _| assert!(ws.turn_running(&id)));
        let asked = claude.sent();
        assert!(
            !asked
                .iter()
                .any(|c| matches!(c, Command::MakeWay | Command::ReadNow)),
            "{asked:?}"
        );
    });
}

#[test]
fn stop_ends_a_turn_the_agent_began_itself() {
    run(async |cx| {
        let trek = open(cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        // Pressed before there's any output, too.
        for output in [vec![], vec![runs("toolu_1", "sleep 30")]] {
            claude.says(&trek, cx, [init()].into_iter().chain(output));
            claude.sent();
            trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
            let asked = claude.sent();
            assert!(
                asked.iter().any(|c| matches!(c, Command::Interrupt)),
                "{asked:?}"
            );
            let stopped = json!({"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_tools","session_id":"s"});
            claude.says(&trek, cx, [stopped]);
            trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
        }
    });
}

/// Two turns of Claude's own right after each other, and a message sent between them, which crosses
/// with the beginning of the second: it's sent once, and the thread is at work until it's answered.
#[test]
fn a_message_between_two_turns_the_agent_began_itself_is_answered_once() {
    run(async |cx| {
        let trek = open(cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        claude.says(
            &trek,
            cx,
            [
                init(),
                answers("The first is in."),
                done("The first is in."),
            ],
        );
        trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
        let text = "What is 2+3?";
        let uuid = claude.hears(&trek, cx, text);
        for line in [
            init(),
            state(&uuid, "queued"),
            answers("The second is in."),
            done("The second is in."),
            state(&uuid, "started"),
            init(),
            echo(&uuid, text),
            answers("It's 5."),
        ] {
            claude.says(&trek, cx, [line]);
            trek.read(cx, |ws, _| assert!(ws.turn_running(&id)));
        }
        claude.says(&trek, cx, [done("It's 5.")]);
        pass(cx, Duration::from_secs(5));
        trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
        let items = trek.items(cx, &id);
        let asked = items.iter().filter(|i| matches!(i, Item::User { .. }));
        assert_eq!(asked.count(), 1);
        assert!(
            matches!(items.iter().rfind(|i| matches!(i, Item::Assistant { .. })), Some(Item::Assistant { text }) if text == "It's 5."),
            "{items:?}"
        );
        let again = claude.sent();
        assert!(
            !again.iter().any(|c| matches!(c, Command::Prompt { .. })),
            "{again:?}"
        );
    });
}

#[test]
fn another_agent_s_message_waits_for_the_step() {
    run(async |cx| {
        let trek = open(cx);
        let starter = trek.quiet_thread(cx);
        let id = trek
            .update(cx, |ws, cx| {
                let ask = serde_json::json!({ "prompt": "mock:wait 600s", "title": "Build it" });
                ws.start_agent_thread(&starter, &ask, cx)
            })
            .expect("a thread");
        let tid = id.clone();
        trek.wait(cx, "a call to run", move |ws| watching(ws, &tid))
            .await;
        trek.update(cx, |ws, cx| {
            ws.send_to_thread(&starter, &id, Some("when you get to it"), None, cx)
        })
        .expect("sent");
        pass(cx, STEER_GRACE);
        pass(cx, Duration::from_secs(10));
        trek.read(cx, |ws, _| {
            assert!(watching(ws, &id), "{:?}", call(ws, &id));
            assert!(ws.steers(&id).is_empty());
        });
    });
}

/// What an agent waits for through Trek ends as the user writes, without the grace: nothing is
/// lost by it, and the work goes on.
#[test]
fn a_wait_for_a_sub_agent_ends_at_once_and_the_sub_agent_works_on() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:consult mock:long 600s");
        let tid = id.clone();
        trek.wait(cx, "the sub-agent to work", move |ws| {
            (ws.threads.iter())
                .any(|t| t.parent_id.as_deref() == Some(&tid) && ws.turn_running(&t.id))
        })
        .await;
        trek.send(cx, "how is it going?");
        let tid = id.clone();
        trek.wait(cx, "the message to be read", move |ws| {
            heard(ws, &tid, "how is it going?")
        })
        .await;
        trek.read(cx, |ws, _| {
            let child = (ws.threads.iter())
                .find(|t| t.parent_id.as_deref() == Some(&id))
                .unwrap();
            assert!(ws.turn_running(&child.id), "its work goes on");
            let (_, output) = call(ws, &id).unwrap();
            assert!(
                output.contains("The user has sent you a message"),
                "{output}"
            );
        });
    });
}

/// Over the Agent Client Protocol nobody says what the agent has read: a message is behind what ran
/// as it was sent, and no more.
#[test]
fn an_agent_that_never_says_what_it_read_is_waited_for_behind_what_ran() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let (tx, sent) = async_channel::unbounded();
        // (The mock's own is kept: closed, its session would end.)
        let _mock = trek.update(cx, |ws, _| {
            let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
            t.agent = AgentId::Acp("somebody".into());
            ws.live.get_mut(&id).unwrap().commands.replace(tx)
        });
        trek.send(cx, "look at the logs first");
        pass(cx, STEER_GRACE);
        assert_eq!(
            says(&trek, cx, &id),
            ["Waiting for linear wait_for_issue TRAIL-12 to finish"]
        );
        trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap();
        assert_eq!(
            says(&trek, cx, &id),
            ["Stopping linear wait_for_issue TRAIL-12"]
        );
        let sent: Vec<Command> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        assert!(matches!(sent.last(), Some(Command::ReadNow)), "{sent:?}");
        trek.update(cx, |ws, cx| {
            let call = ws.live[&id].items.iter().find_map(|i| match i {
                Item::Tool { id, .. } => Some(id.clone()),
                _ => None,
            });
            let done = AgentEvent::ToolFinished {
                id: call.unwrap(),
                output: "done".into(),
                ok: true,
            };
            let next = AgentEvent::ToolStarted {
                id: "next".into(),
                title: "Run command".into(),
                detail: "tail -f app.log".into(),
            };
            ws.apply_events(&id, vec![done, next], cx);
        });
        assert!(says(&trek, cx, &id).is_empty());
        // Sent with nothing running, there's nothing to say it waits on.
        trek.update(cx, |ws, cx| {
            let done = AgentEvent::ToolFinished {
                id: "next".into(),
                output: "done".into(),
                ok: true,
            };
            ws.apply_events(&id, vec![done], cx);
        });
        trek.send(cx, "and the config");
        pass(cx, Duration::from_secs(5));
        assert!(says(&trek, cx, &id).is_empty());
    });
}

fn row(trek: &Trek, cx: &mut TestAppContext, id: &str) -> tr::ThreadSummary {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| {
        ws.remote_request(tr::HostRequest::Snapshot { reply }, cx)
    });
    cx.run_until_parked();
    let all = rx.try_recv().expect("answered").unwrap().threads;
    all.into_iter().find(|t| t.id == id).expect("listed")
}

fn act(
    trek: &Trek,
    cx: &mut TestAppContext,
    req: tr::QueueActionRequest,
) -> tr::HostResult<Option<String>> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| {
        ws.remote_request(tr::HostRequest::QueueAction { req, reply }, cx)
    });
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}
