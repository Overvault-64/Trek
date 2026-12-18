//! Google accounts in Settings › Connections, with a stand-in for Google on this computer
//! (`trek_agents::stand_in`): one sign-in an account for its six apps, what happens when one is
//! refused, the same account twice, 23 sign-ins of an earlier Trek, what a bot was given, the
//! user's own client beside Trek's and going over to the other one, one nobody signed in to,
//! removing, what agents are told, and what a phone is sent.
//!
//! Nothing here is a real account, client or token.

mod common;

use base64::Engine as _;
use common::{Trek, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::sync::{Arc, Mutex, MutexGuard};
use trek_agents::{McpTransport, mcp_oauth::Saved, stand_in};
use trek_app::workspace::bots::NewTrekBot;
use trek_app::workspace::{McpCheck, McpSignIn, Route, SettingsPage};
use trek_core::bots::access::{Access, Conn, Grant};
use trek_core::bots::events::On;
use trek_core::mcp_accounts::{self, Account, AppState, Family};
use trek_core::mcp_catalog::{self, Entry};
use trek_core::settings::{McpServerConfig, secrets};
use trek_remote as tr;

const MAYA: &str = "maya@example.com";
const STUDIO: &str = "studio@example.com";
const CLUB: &str = "club@example.com";
const SCHOOL: &str = "maya@school.example.com";
const APPS: [&str; 6] = [
    "gmail",
    "googledrive",
    "googledocs",
    "googlesheets",
    "googleslides",
    "googlecalendar",
];

fn entry(id: &str) -> &'static Entry {
    mcp_catalog::by_id(id).unwrap()
}

/// What an app's server wants of a token: the permission that does its work.
fn scope_of(app: &str) -> &'static str {
    match app {
        "gmail" => "gmail.modify",
        "googledrive" => "drive.file",
        "googledocs" => "auth/documents",
        "googlesheets" => "auth/spreadsheets",
        "googleslides" => "auth/presentations",
        _ => "calendar.events",
    }
}

/// What every permission of an app's own has in it: the boxes left unticked on Google's page.
fn boxes_of(app: &str) -> &'static str {
    match app {
        "gmail" => "auth/gmail.",
        "googledrive" => "auth/drive",
        "googlecalendar" => "auth/calendar.",
        _ => scope_of(app),
    }
}

// ---------- Google, here ----------

#[derive(Default)]
struct Books {
    /// Access tokens given, with whose each is and what it's for.
    tokens: HashMap<String, (String, String)>,
    given: usize,
    /// Every request, as "METHOD path".
    asked: Vec<String>,
    /// The clients the codes were traded as.
    clients: Vec<String>,
    /// Answer "who is this?" with an error.
    silent: bool,
    /// Say nothing about who signed in with a sign-in either.
    nameless: bool,
    /// Take a new client from whoever asks, as Google doesn't and others do.
    registers: bool,
}

struct Google {
    base: String,
    books: Arc<Mutex<Books>>,
}

impl Drop for Google {
    fn drop(&mut self) {
        stand_in::google(None);
        stand_in::another(None);
        mcp_catalog::with_trek_clients_for_tests(false);
    }
}

/// One test at a time: the stand-in, Trek's client and the Keychain's stand-in are the process's.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Google {
    fn open() -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let books: Arc<Mutex<Books>> = Default::default();
        let (me, its) = (base.clone(), books.clone());
        std::thread::spawn(move || {
            for sock in listener.incoming().flatten() {
                let (me, its) = (me.clone(), its.clone());
                std::thread::spawn(move || answer(sock, &me, &its));
            }
        });
        // What another test left in the Keychain's stand-in isn't this one's.
        for app in APPS {
            secrets::delete_mcp_sign_in(app);
            for n in 2..=4 {
                secrets::delete_mcp_sign_in(&format!("{app}-{n}"));
            }
        }
        stand_in::google(Some(&base));
        mcp_catalog::with_trek_clients_for_tests(true);
        Self { base, books }
    }

    fn books(&self) -> MutexGuard<'_, Books> {
        self.books.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// How often `path` was asked for.
    fn asked(&self, path: &str) -> usize {
        self.books()
            .asked
            .iter()
            .filter(|a| a.contains(path))
            .count()
    }

    /// A sign-in as an earlier Trek kept one: an app's own, with nothing saying whose it is.
    fn older_sign_in(&self, address: &str, app: &str) -> String {
        let mut books = self.books();
        books.given += 1;
        let access = format!("older-{}", books.given);
        let scope = stand_in::scope_before(app);
        books
            .tokens
            .insert(access.clone(), (address.into(), scope.clone()));
        Saved {
            issuer: format!("{}/accounts.google.com", self.base),
            token_endpoint: format!("{}/oauth2.googleapis.com/token", self.base),
            client_id: "an-older-client".into(),
            client_secret: None,
            auth_method: "none".into(),
            port: 1,
            resource: entry(app).url.into(),
            access,
            refresh: Some("older".into()),
            expires_at: None,
            scope: Some(scope),
            who: None,
        }
        .text()
    }
}

fn answer(mut sock: std::net::TcpStream, me: &str, books: &Mutex<Books>) {
    let mut raw = vec![];
    let mut buf = [0u8; 8192];
    let (head, body) = loop {
        let n = sock.read(&mut buf).unwrap_or(0);
        if n == 0 {
            return;
        }
        raw.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&raw).to_string();
        let Some(split) = text.find("\r\n\r\n") else {
            continue;
        };
        let len = (text[..split].lines())
            .find_map(|l| {
                let l = l.to_ascii_lowercase();
                l.strip_prefix("content-length:")?
                    .trim()
                    .parse::<usize>()
                    .ok()
            })
            .unwrap_or(0);
        if raw.len() >= split + 4 + len {
            let body = String::from_utf8_lossy(&raw[split + 4..split + 4 + len]).to_string();
            break (text[..split].to_string(), body);
        }
    };
    let line = head.lines().next().unwrap_or_default().to_string();
    let mut words = line.split_whitespace();
    let (method, target) = (
        words.next().unwrap_or_default(),
        words.next().unwrap_or_default(),
    );
    let path = target.split('?').next().unwrap_or_default();
    let mut books = books.lock().unwrap_or_else(|e| e.into_inner());
    books.asked.push(format!("{method} {path}"));
    let bearer = (head.lines())
        .find_map(|l| {
            l.strip_prefix("authorization: Bearer ")
                .or(l.strip_prefix("Authorization: Bearer "))
        })
        .map(str::to_string);
    let who = bearer.and_then(|b| books.tokens.get(&b).cloned());
    let reply = |status: &str, headers: &str, body: Value| {
        let body = body.to_string();
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    };
    let ok = |body: Value| reply("200 OK", "", body);
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let said = match (method, parts.as_slice()) {
        // Where a server's sign-in is.
        ("GET", [".well-known", "oauth-protected-resource", host, rest @ ..]) => ok(json!({
            "resource": format!("{me}/{host}/{}", rest.join("/")),
            "authorization_servers": [format!("{me}/accounts.google.com")],
        })),
        // As Google's is, it lists no scopes: `openid email` has to be asked for unprompted.
        (
            "GET",
            [
                ".well-known",
                "oauth-authorization-server",
                "accounts.google.com",
            ],
        ) => {
            let mut said = json!({
                "issuer": format!("{me}/accounts.google.com"),
                "authorization_endpoint": format!("{me}/accounts.google.com/o/oauth2/v2/auth"),
                "token_endpoint": format!("{me}/oauth2.googleapis.com/token"),
                "code_challenge_methods_supported": ["S256"],
                "token_endpoint_auth_methods_supported": ["client_secret_post"],
            });
            if books.registers {
                said["registration_endpoint"] = format!("{me}/register").into();
            }
            ok(said)
        }
        ("POST", ["register"]) => ok(json!({ "client_id": "registered" })),
        ("POST", ["oauth2.googleapis.com", "token"]) => {
            let form: HashMap<String, String> = url::form_urlencoded::parse(body.as_bytes())
                .into_owned()
                .collect();
            let (code, client) = (form.get("code").cloned(), form["client_id"].clone());
            match code.and_then(|c| serde_json::from_str::<Value>(&c).ok()) {
                Some(code) => {
                    books.given += 1;
                    let n = books.given;
                    let access = format!("access-{n}");
                    let (email, scope) = (
                        code["email"].as_str().unwrap().to_string(),
                        code["scope"].as_str().unwrap().to_string(),
                    );
                    books
                        .tokens
                        .insert(access.clone(), (email.clone(), scope.clone()));
                    books.clients.push(client);
                    let part = |v: Value| {
                        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string())
                    };
                    let mut said = json!({
                        "access_token": access, "refresh_token": format!("refresh-{n}"),
                        "expires_in": 3600, "scope": scope,
                    });
                    // Only whoever asks who it is gets told.
                    if scope.split(' ').any(|s| s == "openid") && !books.nameless {
                        said["id_token"] = format!(
                            "{}.{}.x",
                            part(json!({ "alg": "none" })),
                            part(json!({ "email": email }))
                        )
                        .into();
                    }
                    ok(said)
                }
                None => reply("400 Bad Request", "", json!({ "error": "invalid_grant" })),
            }
        }
        // Whose a sign-in is, each asked with what it allows.
        (
            "GET",
            [
                host @ ("gmail.googleapis.com" | "www.googleapis.com"),
                rest @ ..,
            ],
        ) => {
            let (needs, body): (&str, fn(&str) -> Value) = match (*host, rest) {
                ("gmail.googleapis.com", _) => ("gmail.", |w| json!({ "emailAddress": w })),
                (_, ["drive", ..]) => ("drive.", |w| json!({ "user": { "emailAddress": w } })),
                _ => ("calendar.", |w| json!({ "id": w })),
            };
            match who.filter(|(_, scope)| scope.contains(needs) && !books.silent) {
                Some((email, _)) => ok(body(&email)),
                None => reply("403 Forbidden", "", json!({})),
            }
        }
        ("POST", [host, "mcp", rest @ ..]) => {
            let app = host.trim_end_matches("mcp.googleapis.com");
            let app = match app {
                "gmail" => "gmail".to_string(),
                other => format!("google{other}"),
            };
            let Some((email, scope)) = who else {
                let at = format!(
                    "WWW-Authenticate: Bearer resource_metadata=\"{me}/.well-known/oauth-protected-resource/{host}/mcp{}\"\r\n",
                    rest.iter().map(|p| format!("/{p}")).collect::<String>()
                );
                let _ = sock.write_all(reply("401 Unauthorized", &at, json!({})).as_bytes());
                return;
            };
            if !scope.contains(scope_of(&app)) {
                let _ = sock.write_all(reply("403 Forbidden", "", json!({})).as_bytes());
                return;
            }
            let asked: Value = serde_json::from_str(&body).unwrap_or_default();
            let result = match asked["method"].as_str().unwrap_or_default() {
                "initialize" => json!({
                    "protocolVersion": "2025-06-18", "capabilities": { "tools": {} },
                    "serverInfo": { "name": app, "version": "1" },
                }),
                "tools/list" => json!({ "tools": [
                    { "name": "search", "description": "Find things.", "inputSchema": { "type": "object" } },
                    { "name": "change", "description": "Change things.", "inputSchema": { "type": "object" } },
                ] }),
                "tools/call" => {
                    json!({ "content": [{ "type": "text", "text": format!("{app} of {email}") }] })
                }
                _ => json!({}),
            };
            ok(json!({ "jsonrpc": "2.0", "id": asked["id"], "result": result }))
        }
        _ => reply("404 Not Found", "", json!({})),
    };
    drop(books);
    let _ = sock.write_all(said.as_bytes());
}

// ---------- the user ----------

/// Run `work`, which blocks, while the workspace carries on.
async fn off_thread<T: Send + 'static>(
    cx: &mut TestAppContext,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let work = std::thread::spawn(work);
    while !work.is_finished() {
        cx.run_until_parked();
        cx.background_executor
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
    work.join().unwrap()
}

/// The page the sign-in `key` sent the browser to.
async fn page(trek: &Trek, cx: &mut TestAppContext, key: &str) -> HashMap<String, String> {
    trek.wait(cx, "the browser to be sent off", |ws| {
        matches!(ws.mcp_sign_ins.get(key), Some(McpSignIn::Waiting { .. }))
    })
    .await;
    let Some(McpSignIn::Waiting { url, .. }) =
        trek.read(cx, |ws, _| ws.mcp_sign_ins.get(key).cloned())
    else {
        unreachable!()
    };
    url::Url::parse(&url)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect()
}

/// Google's page: the user picks `who` and leaves every box ticked but `without`'s.
async fn allow(trek: &Trek, cx: &mut TestAppContext, key: &str, who: &str, without: &[&str]) {
    let asked = page(trek, cx, key).await;
    let scope: Vec<&str> = asked["scope"]
        .split(' ')
        .filter(|s| !without.iter().any(|app| s.contains(boxes_of(app))))
        .collect();
    let code = json!({ "email": who, "scope": scope.join(" ") }).to_string();
    back(cx, &asked, &[("code", &code)]).await;
    let key = key.to_string();
    trek.wait(cx, "the sign-in to be over", move |ws| {
        !ws.mcp_sign_ins.get(&key).is_some_and(McpSignIn::busy)
    })
    .await;
}

/// The browser comes back to Trek's port.
async fn back(cx: &mut TestAppContext, asked: &HashMap<String, String>, with: &[(&str, &str)]) {
    let mut at = url::Url::parse(&asked["redirect_uri"]).unwrap();
    (at.query_pairs_mut())
        .extend_pairs(with)
        .append_pair("state", &asked["state"]);
    off_thread(cx, move || {
        let host = format!("127.0.0.1:{}", at.port().unwrap());
        let mut sock = std::net::TcpStream::connect(&host).unwrap();
        let target = &at[url::Position::BeforePath..];
        sock.write_all(
            format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
        let _ = sock.read_to_string(&mut String::new());
    })
    .await;
}

fn servers(trek: &Trek, cx: &TestAppContext) -> Vec<McpServerConfig> {
    trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.clone())
}

fn accounts(trek: &Trek, cx: &TestAppContext) -> Vec<Account> {
    mcp_accounts::group(&servers(trek, cx), Family::Google).accounts
}

fn states(a: &Account) -> Vec<AppState> {
    a.apps.iter().map(|a| a.state).collect()
}

fn addresses(trek: &Trek, cx: &TestAppContext) -> Vec<String> {
    (accounts(trek, cx).iter())
        .map(|a| a.address.clone())
        .collect()
}

fn connections(trek: &Trek, cx: &mut TestAppContext) {
    trek.update(cx, |ws, cx| {
        ws.navigate(Route::Settings(SettingsPage::Connections), cx)
    });
    cx.simulate_window_resize(
        trek.window,
        gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(4400.)),
    );
    trek.render(cx);
}

/// What the page says now.
fn shown(trek: &Trek, cx: &mut TestAppContext) -> Vec<String> {
    trek.render(cx);
    trek_app::settings_view::shown::take();
    trek.render(cx);
    trek_app::settings_view::shown::take()
}

/// The key of the sign-in to a new account that's under way.
fn new_sign_in(trek: &Trek, cx: &TestAppContext) -> String {
    trek.read(cx, |ws, _| {
        let all = ws.new_account_sign_ins(Family::Google);
        all.last().expect("a sign-in to a new account").0.clone()
    })
}

async fn add(trek: &Trek, cx: &mut TestAppContext, who: &str, without: &[&str]) {
    trek.update(cx, |ws, cx| {
        ws.add_connected_account(Family::Google, &[], cx)
    })
    .expect("started");
    let key = new_sign_in(trek, cx);
    allow(trek, cx, &key, who, without).await;
}

/// 23 connections of an earlier Trek: four accounts, each app signed in to on its own, nothing
/// saying whose, and the fourth without Gmail.
fn separate(google: &Google) -> Vec<McpServerConfig> {
    let mut servers: Vec<McpServerConfig> = vec![];
    for address in [MAYA, STUDIO, CLUB, SCHOOL] {
        for app in APPS {
            if address == SCHOOL && app == "gmail" {
                continue;
            }
            let mut s = entry(app).another_account(&servers);
            s.signed_in = true;
            secrets::set_mcp_sign_in(&s.name, &google.older_sign_in(address, app)).unwrap();
            servers.push(s);
        }
    }
    servers
}

/// A bot that looks for recruiters' emails in connection `gmail` by itself.
fn watcher(trek: &Trek, cx: &mut TestAppContext) -> String {
    trek.update(cx, |ws, cx| {
        let new = NewTrekBot {
            name: "Quill".into(),
            agent: Some(common::mock()),
            ..Default::default()
        };
        let bot = ws.bot_add_trek(new, cx).expect("a bot");
        let mut access = Access::safe();
        access.set("gmail", true);
        ws.bot_set_access(&bot, access, cx);
        ws.bot_event_switch(&bot, On::Recruiter, true, cx);
        ws.bot_event_mailbox(&bot, "gmail", cx);
        assert!(
            ws.bot_events(&bot)
                .watch(On::Recruiter)
                .ready(On::Recruiter)
        );
        bot
    })
}

fn watches(trek: &Trek, cx: &TestAppContext, bot: &str) -> bool {
    trek.read(cx, |ws, _| ws.bot_events(bot).watch(On::Recruiter).on)
}

// ---------- the tests ----------

/// One click on Add account, one trip to Google, six apps: and again, from the same button, for
/// the next one, with nothing opened or closed in between.
#[test]
fn one_sign_in_covers_six_apps_and_add_account_stays_where_it_is() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let trek = common::open(cx);
        add(&trek, cx, MAYA, &[]).await;
        connections(&trek, cx);
        assert_eq!(addresses(&trek, cx), [MAYA]);
        let all = servers(&trek, cx);
        assert_eq!(
            all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            APPS
        );
        let key = all[0].sign_in.clone();
        assert!(!key.is_empty() && all.iter().all(|s| s.sign_in == key && s.enabled));
        assert_eq!(
            google.asked("oauth2.googleapis.com/token"),
            1,
            "one sign-in"
        );
        // Every app works with it.
        for app in APPS {
            trek.wait(cx, "each app to work", move |ws| {
                matches!(ws.mcp_checks.get(app), Some(McpCheck::Works(_)))
            })
            .await;
        }
        // What's kept is in the Keychain once, and nowhere in the settings.
        let kept = Saved::parse(&secrets::mcp_sign_in(&key).expect("kept")).unwrap();
        assert!(APPS.iter().all(|a| secrets::mcp_sign_in(a).is_none()));
        let file = trek.read(cx, |ws, _| ws.settings.to_toml().unwrap());
        assert!(!file.contains(&kept.access));

        for (n, who) in [STUDIO, CLUB].into_iter().enumerate() {
            trek.render(cx);
            trek.click(cx, "mcp-add-account-google");
            trek.render(cx);
            let key = new_sign_in(&trek, cx);
            let line = gpui_kit::SharedString::from(format!("mcp-new-{key}-cancel"));
            assert!(trek.visible(cx, line), "its own line has Cancel");
            assert!(trek.visible(cx, "mcp-add-account-google"));
            allow(&trek, cx, &key, who, &[]).await;
            assert_eq!(accounts(&trek, cx).len(), n + 2);
        }
        let said = shown(&trek, cx);
        for who in [MAYA, STUDIO, CLUB, "3 accounts"] {
            assert!(said.iter().any(|t| t == who), "{who}: {said:?}");
        }
        // One whole account is switched off and on by its one switch.
        trek.click(cx, "mcp-account-on-google-1");
        trek.render(cx);
        assert_eq!(states(&accounts(&trek, cx)[1]), [AppState::Off; 6]);
        assert_eq!(states(&accounts(&trek, cx)[0]), [AppState::On; 6]);
        trek.click(cx, "mcp-account-on-google-1");
        assert_eq!(states(&accounts(&trek, cx)[1]), [AppState::On; 6]);
    });
}

/// A box left unticked on Google's page costs that app alone: the others work, and it's asked for
/// again by itself.
#[test]
fn an_app_google_didnt_allow_never_takes_the_others_with_it() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = common::open(cx);
        add(&trek, cx, MAYA, &["googlesheets"]).await;
        connections(&trek, cx);
        let maya = accounts(&trek, cx).remove(0);
        assert_eq!(
            maya.app(entry("googlesheets")).unwrap().state,
            AppState::Refused
        );
        assert_eq!(
            maya.apps.iter().filter(|a| a.state == AppState::On).count(),
            5
        );
        let said = shown(&trek, cx);
        assert!(
            said.iter().any(|t| t == "Sheets was left unticked"),
            "{said:?}"
        );
        // Asked for again, it starts with the same account and asks for all of it, as a sign-in
        // takes the place of the last.
        trek.update(cx, |ws, cx| {
            ws.set_account_app("gmail", entry("googlesheets"), true, cx);
            // Under way at once: a phone that asked keeps looking for how it goes.
            let (_, account) = ws.account_of("gmail").expect("the account");
            let (_, at) = ws.account_sign_in(&account).expect("a sign-in");
            assert!(at.busy());
        });
        let asked = page(&trek, cx, "gmail").await;
        assert_eq!(asked["login_hint"], MAYA);
        assert_eq!(asked["prompt"], "consent");
        allow(&trek, cx, "gmail", MAYA, &[]).await;
        let all = accounts(&trek, cx);
        assert_eq!(all.len(), 1);
        assert_eq!(states(&all[0]), [AppState::On; 6]);
        let said = shown(&trek, cx);
        assert!(
            !said.iter().any(|t| t.contains("left unticked")),
            "{said:?}"
        );
    });
}

/// A whole sign-in that's declined, or that comes back with nothing ticked, changes nothing and
/// says why; it's tried again for fewer apps.
#[test]
fn a_declined_sign_in_changes_nothing_and_is_tried_again() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = common::open(cx);
        add(&trek, cx, MAYA, &[]).await;
        let before = servers(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.add_connected_account(Family::Google, &[], cx)
        });
        let key = new_sign_in(&trek, cx);
        let asked = page(&trek, cx, &key).await;
        back(cx, &asked, &[("error", "access_denied")]).await;
        let at = key.clone();
        trek.wait(cx, "why it failed", move |ws| {
            matches!(ws.mcp_sign_ins.get(&at), Some(McpSignIn::Failed(_)))
        })
        .await;
        assert_eq!(servers(&trek, cx), before);
        connections(&trek, cx);
        let said = shown(&trek, cx);
        assert!(
            said.iter().any(|t| t == "It was declined in the browser."),
            "{said:?}"
        );
        // Again, for two apps.
        trek.update(cx, |ws, cx| {
            let two = vec![entry("gmail"), entry("googlecalendar")];
            ws.retry_account_sign_in(&key, Some(two), cx)
        });
        let asked = page(&trek, cx, &key).await;
        assert_eq!(
            asked["scope"].replace("https://www.googleapis.com/auth/", ""),
            "openid email gmail.modify calendar.calendarlist.readonly calendar.events"
        );
        // Every box unticked is nothing to connect.
        allow(&trek, cx, &key, STUDIO, &["gmail", "googlecalendar"]).await;
        let why = trek.read(cx, |ws, _| ws.mcp_sign_ins.get(&key).cloned());
        assert!(
            matches!(&why, Some(McpSignIn::Failed(w)) if w.contains("No app was ticked")),
            "{why:?}"
        );
        assert_eq!(servers(&trek, cx), before);
        trek.update(cx, |ws, cx| ws.cancel_account_sign_in(&key, cx));
        assert!(trek.read(cx, |ws, _| {
            ws.new_account_sign_ins(Family::Google).is_empty()
        }));
    });
}

/// The account that's here already, picked again in the browser: one account still, refreshed,
/// and its older sign-in gone from the Keychain. And one that isn't the one asked for changes
/// nothing.
#[test]
fn the_same_account_twice_is_one_account() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = common::open(cx);
        add(&trek, cx, MAYA, &[]).await;
        let first = servers(&trek, cx)[0].sign_in.clone();
        let bot = watcher(&trek, cx);
        add(&trek, cx, "Maya@Example.com", &[]).await;
        let all = servers(&trek, cx);
        assert_eq!((all.len(), accounts(&trek, cx).len()), (6, 1));
        assert!(watches(&trek, cx, &bot), "it's the inbox it was");
        assert_ne!(all[0].sign_in, first);
        trek.wait_until(cx, "the older sign-in to be deleted", |_, _| {
            secrets::mcp_sign_in(&first).is_none()
        })
        .await;
        assert!(secrets::mcp_sign_in(&all[0].sign_in).is_some());
        // Signing in to Maya again and picking another account.
        trek.update(cx, |ws, cx| ws.sign_in_connected_account("gmail", &[], cx));
        allow(&trek, cx, "gmail", STUDIO, &[]).await;
        let why = trek.read(cx, |ws, _| ws.mcp_sign_ins.get("gmail").cloned());
        assert!(
            matches!(&why, Some(McpSignIn::Failed(w)) if w.contains(STUDIO) && w.to_lowercase().contains(MAYA)),
            "{why:?}"
        );
        assert_eq!(servers(&trek, cx), all);
    });
}

/// Someone with 23 separate sign-ins opens this version: four accounts, each by its address, with
/// nobody sent to Google. The fourth, which never had Gmail, is calm about it; switching Gmail on
/// there is one click and one trip. And a bot reaches afterwards exactly what it did before.
#[test]
fn twenty_three_sign_ins_become_four_accounts_and_bots_keep_what_they_had() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let older = separate(&google);
        let trek = common::open_with(cx, |s| s.tools.mcp_servers = older.clone());
        assert_eq!(older.len(), 23);

        // A bot with one mailbox, every calendar, and one Drive by name.
        let given = Access {
            connections: vec![
                Grant::Connection("gmail-2".into()),
                Grant::Connection("googledrive".into()),
                Grant::Kind {
                    kind: "googlecalendar".into(),
                },
            ],
            ..Default::default()
        };
        let reaches = |all: &[McpServerConfig]| -> Vec<String> {
            (all.iter())
                .filter(|s| {
                    given.has(Conn {
                        name: &s.name,
                        kind: mcp_catalog::kind_of(s),
                    })
                })
                .map(|s| format!("{} {} {}", s.name, s.url.as_deref().unwrap(), s.enabled))
                .collect()
        };
        let before = reaches(&older);
        assert_eq!(before.len(), 6);

        connections(&trek, cx);
        trek.wait(cx, "whose they are", |ws| {
            ws.settings
                .tools
                .mcp_servers
                .iter()
                .all(|s| !s.signed_in_as.is_empty())
        })
        .await;
        assert_eq!(addresses(&trek, cx), [MAYA, STUDIO, CLUB, SCHOOL]);
        assert_eq!(
            google.asked("oauth2.googleapis.com/token"),
            0,
            "nobody signed in again"
        );
        let named = servers(&trek, cx);
        assert_eq!(reaches(&named), before);
        for (was, is) in older.iter().zip(&named) {
            assert_eq!((&was.name, was.sign_in_key()), (&is.name, is.sign_in_key()));
        }
        for name in named.iter().map(|s| s.name.clone()) {
            assert!(
                secrets::mcp_sign_in(&name).is_some(),
                "{name} keeps its sign-in"
            );
            trek.wait(cx, "each to work as it did", move |ws| {
                matches!(ws.mcp_checks.get(&name), Some(McpCheck::Works(_)))
            })
            .await;
        }
        let said = shown(&trek, cx);
        for t in [MAYA, STUDIO, CLUB, SCHOOL, "4 accounts"] {
            assert!(said.iter().any(|s| s == t), "{t}: {said:?}");
        }
        // Gmail is simply off at school: not an error, and nothing asks for anything.
        for loud in [
            "left unticked",
            "Sign in",
            "Not signed in",
            "needs you to",
            "ended",
        ] {
            assert!(!said.iter().any(|s| s.contains(loud)), "{loud}: {said:?}");
        }
        let school = accounts(&trek, cx).remove(3);
        assert_eq!(states(&school)[0], AppState::Off);
        assert_eq!(states(&school)[1..], [AppState::On; 5]);

        // One click on its faded Gmail, one trip to Google.
        trek.click(cx, "mcp-app-google-3-gmail");
        let key = school.lead().to_string();
        let asked = page(&trek, cx, &key).await;
        assert_eq!(asked["login_hint"], SCHOOL);
        // All six at once, and less than each of them asked for on its own before.
        assert_eq!(
            asked["scope"].replace("https://www.googleapis.com/auth/", ""),
            "openid email gmail.modify drive.readonly drive.file documents spreadsheets \
             presentations calendar.calendarlist.readonly calendar.events"
        );
        allow(&trek, cx, &key, SCHOOL, &[]).await;
        assert_eq!(google.asked("oauth2.googleapis.com/token"), 1);
        let school = accounts(&trek, cx).remove(3);
        assert_eq!(states(&school), [AppState::On; 6]);
        let now = servers(&trek, cx);
        assert_eq!(now.len(), 24);
        // The account's five old sign-ins are replaced, and only they are.
        let replaced = school.connections.clone();
        trek.wait_until(cx, "its older sign-ins to be deleted", |_, _| {
            (replaced.iter()).all(|c| secrets::mcp_sign_in(c).is_none())
        })
        .await;
        assert!(secrets::mcp_sign_in("googledrive").is_some());
        // The new mailbox is nobody's who was given others by name.
        assert_eq!(reaches(&now), before);
        // Every mailbox, given by kind, has always meant the ones added later too.
        let every = Access {
            connections: vec![Grant::Kind {
                kind: "gmail".into(),
            }],
            ..Default::default()
        };
        let conn = Conn {
            name: "gmail-4",
            kind: Some("gmail"),
        };
        assert!(every.has(conn) && !given.has(conn));
    });
}

/// Someone who only wants Docs doesn't give Trek their Drive. Drive is its own click, with a trip
/// to Google that asks for it; and the list of calendars by itself isn't Calendar.
#[test]
fn docs_alone_never_asks_for_the_drive() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let trek = common::open(cx);
        trek.update(cx, |ws, cx| {
            ws.add_connected_account(Family::Google, &[entry("googledocs")], cx)
        })
        .expect("started");
        let key = new_sign_in(&trek, cx);
        let asked = page(&trek, cx, &key).await;
        assert_eq!(
            asked["scope"],
            "openid email https://www.googleapis.com/auth/documents"
        );
        allow(&trek, cx, &key, MAYA, &[]).await;
        assert_eq!(addresses(&trek, cx), [MAYA], "named without asking Drive");
        assert_eq!(google.asked("www.googleapis.com/drive"), 0);
        trek.wait(cx, "Docs to work", |ws| {
            matches!(ws.mcp_checks.get("googledocs"), Some(McpCheck::Works(_)))
        })
        .await;
        trek.update(cx, |ws, cx| {
            ws.set_account_app("googledocs", entry("googledrive"), true, cx)
        });
        let asked = page(&trek, cx, "googledocs").await;
        assert!(asked["scope"].contains("drive.readonly"));
        allow(&trek, cx, "googledocs", MAYA, &[]).await;
        let maya = accounts(&trek, cx).remove(0);
        let on: Vec<_> = (maya.apps.iter())
            .filter(|a| a.state == AppState::On)
            .map(|a| a.entry.id)
            .collect();
        assert_eq!(on, ["googledrive", "googledocs"]);
        // "Edit your events" unticked, the list of calendars left ticked.
        trek.update(cx, |ws, cx| {
            ws.set_account_app("googledocs", entry("googlecalendar"), true, cx)
        });
        let asked = page(&trek, cx, "googledocs").await;
        let scope = asked["scope"].replace("https://www.googleapis.com/auth/calendar.events", "");
        let code = json!({ "email": MAYA, "scope": scope.trim() }).to_string();
        back(cx, &asked, &[("code", &code)]).await;
        trek.wait(cx, "the sign-in to be over", |ws| {
            !(ws.mcp_sign_ins.get("googledocs")).is_some_and(McpSignIn::busy)
        })
        .await;
        let maya = accounts(&trek, cx).remove(0);
        let calendar = maya.app(entry("googlecalendar")).unwrap();
        assert_eq!(calendar.state, AppState::Refused);
    });
}

/// Sign-ins nobody can put an address to are still shown under Google, with the way to fix it.
#[test]
fn a_sign_in_google_wont_name_still_shows_with_a_way_to_fix_it() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        google.books().silent = true;
        let mut older = separate(&google);
        older.truncate(2);
        let trek = common::open_with(cx, |s| s.tools.mcp_servers = older);
        connections(&trek, cx);
        trek.wait(cx, "Trek to have asked", |ws| !ws.finding_accounts())
            .await;
        trek.wait_until(cx, "Google to have been asked", |_, _| {
            google.asked("gmail.googleapis.com") > 0
        })
        .await;
        trek.wait(cx, "Trek to be done asking", |ws| !ws.finding_accounts())
            .await;
        let said = shown(&trek, cx);
        assert!(said.iter().any(|t| t == "Google"), "{said:?}");
        assert!(
            said.iter().any(|t| t == "Sign in again to name it"),
            "{said:?}"
        );
        // Signed in again, it's the account it was all along. Trek can't tell that, so a bot
        // that looked in its inbox by itself waits to be turned on again.
        let bot = watcher(&trek, cx);
        trek.update(cx, |ws, cx| ws.sign_in_connected_account("gmail", &[], cx));
        allow(&trek, cx, "gmail", MAYA, &[]).await;
        assert!(addresses(&trek, cx).iter().any(|a| a == MAYA));
        assert!(!watches(&trek, cx, &bot));
    });
}

/// A sign-in that doesn't say whose it is keeps the account's name in the list, and is no proof
/// that the inbox is the one a bot was told to look in.
#[test]
fn a_sign_in_that_names_nobody_stops_a_bot_that_looks_in_the_inbox() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let trek = common::open(cx);
        add(&trek, cx, MAYA, &[]).await;
        let bot = watcher(&trek, cx);
        let first = servers(&trek, cx)[0].sign_in.clone();
        {
            let mut books = google.books();
            (books.silent, books.nameless) = (true, true);
        }
        trek.update(cx, |ws, cx| ws.sign_in_connected_account("gmail", &[], cx));
        allow(&trek, cx, "gmail", MAYA, &[]).await;
        assert_ne!(servers(&trek, cx)[0].sign_in, first, "it's signed in anew");
        assert_eq!(addresses(&trek, cx), [MAYA]);
        assert!(!watches(&trek, cx, &bot));
    });
}

/// Trek's client is the one new accounts sign in as, the user's own is picked beside it, and
/// neither choice loses the other or touches an account that's here.
#[test]
fn the_users_own_client_and_treks_stand_side_by_side() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let mine = "123-mine.apps.example.com";
        let trek = common::open_with(cx, |s| s.tools.set_oauth_client("google", mine));
        let secret = format!("own-{}", "s".repeat(12));
        secrets::set_oauth_client_secret("google", &secret).unwrap();
        // One saved by an earlier Trek is kept, and isn't what new ones use.
        add(&trek, cx, MAYA, &[]).await;
        let clients = || google.books().clients.clone();
        assert_ne!(clients()[0], mine);
        connections(&trek, cx);
        trek.update(cx, |ws, cx| ws.pick_oauth_client("google", true, cx));
        add(&trek, cx, STUDIO, &[]).await;
        assert_eq!(clients()[1], mine);
        trek.update(cx, |ws, cx| ws.pick_oauth_client("google", false, cx));
        add(&trek, cx, CLUB, &[]).await;
        assert_eq!(clients()[2], clients()[0]);
        assert_eq!(addresses(&trek, cx), [MAYA, STUDIO, CLUB]);
        assert_eq!(
            trek.read(cx, |ws, _| ws
                .settings
                .tools
                .oauth_client("google")
                .map(str::to_string)),
            Some(mine.to_string())
        );
        assert_eq!(secrets::oauth_client_secret("google"), Some(secret));
        // Each keeps the client it was made with.
        let client = |name: &str| {
            let key = servers(&trek, cx)
                .iter()
                .find(|s| s.name == name)
                .unwrap()
                .sign_in_key()
                .to_string();
            Saved::parse(&secrets::mcp_sign_in(&key).unwrap())
                .unwrap()
                .client_id
        };
        assert_eq!(client("gmail-2"), mine);
        assert_eq!(client("gmail"), client("gmail-3"));
        secrets::delete_oauth_client_secret("google");
    });
}

/// The user's own client, and whether it's the one picked for new accounts.
const MINE: &str = "123-mine.apps.example.com";
fn with_my_client(cx: &mut TestAppContext, picked: bool) -> Trek {
    common::open_with(cx, |s| {
        s.tools.set_oauth_client("google", MINE);
        s.tools.pick_own_client("google", picked);
    })
}

/// The client whose page the sign-in `key` sent the browser to.
async fn client_of_page(trek: &Trek, cx: &mut TestAppContext, key: &str) -> String {
    page(trek, cx, key).await["client_id"].clone()
}

/// An account signed in to again goes as the client that made its sign-in, whichever is picked
/// now: one made for one person is the only one that lets that person in.
#[test]
fn an_account_signs_in_again_as_the_client_that_made_it() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = with_my_client(cx, true);
        add(&trek, cx, MAYA, &["googledocs"]).await;
        trek.update(cx, |ws, cx| ws.pick_oauth_client("google", false, cx));
        add(&trek, cx, STUDIO, &[]).await;
        trek.update(cx, |ws, cx| ws.pick_oauth_client("google", true, cx));
        // Maya's is the user's own, Studio's is Trek's: each again as it was.
        for (name, mine) in [("gmail", true), ("gmail-2", false)] {
            trek.update(cx, |ws, cx| ws.sign_in_connected_account(name, &[], cx));
            assert_eq!(
                client_of_page(&trek, cx, name).await == MINE,
                mine,
                "{name}"
            );
            trek.update(cx, |ws, cx| ws.cancel_account_sign_in(name, cx));
        }
        trek.update(cx, |ws, cx| ws.pick_oauth_client("google", false, cx));
        trek.update(cx, |ws, cx| {
            ws.sign_in_connected_account("gmail", &[entry("googledocs")], cx)
        });
        assert_eq!(client_of_page(&trek, cx, "gmail").await, MINE);
        allow(&trek, cx, "gmail", MAYA, &[]).await;
        assert_eq!(addresses(&trek, cx), [MAYA, STUDIO]);

        // While its sign-in can't be read it goes as new ones do; tried again once it can, as
        // the client that made it.
        let kept = trek.read(cx, |ws, _| {
            let servers = &ws.settings.tools.mcp_servers;
            (servers.iter().find(|s| s.name == "gmail").unwrap())
                .sign_in_key()
                .to_string()
        });
        let head = secrets::mcp_sign_in_account(&kept, 0);
        let part = trek_core::keychain::read(&head).found().unwrap();
        trek_core::keychain::delete(&head).unwrap();
        trek_core::keychain::plant_locked(&head, &part);
        trek.update(cx, |ws, cx| ws.sign_in_connected_account("gmail", &[], cx));
        let asked = page(&trek, cx, "gmail").await;
        assert_ne!(asked["client_id"], MINE);
        back(cx, &asked, &[("error", "access_denied")]).await;
        trek.wait(cx, "why it failed", |ws| {
            matches!(ws.mcp_sign_ins.get("gmail"), Some(McpSignIn::Failed(_)))
        })
        .await;
        trek_core::keychain::allow_outside_trek(&head);
        trek.update(cx, |ws, cx| ws.retry_account_sign_in("gmail", None, cx));
        assert_eq!(client_of_page(&trek, cx, "gmail").await, MINE);
        trek.update(cx, |ws, cx| ws.cancel_account_sign_in("gmail", cx));

        // Its client gone, it's the one there is.
        trek.update(cx, |ws, cx| ws.forget_oauth_client("google", cx));
        trek.update(cx, |ws, cx| ws.sign_in_connected_account("gmail", &[], cx));
        assert_ne!(client_of_page(&trek, cx, "gmail").await, MINE);
        assert_eq!(trek.read(cx, |ws, _| ws.other_client("gmail")), None);
        // A client just given for the app is the one it's signed in with.
        trek.update(cx, |ws, cx| {
            ws.save_oauth_client("google", "456-new", "", entry("gmail"), cx, |_, _, _| {})
        });
        trek.wait(cx, "the new client's page", |ws| {
            matches!(ws.mcp_sign_ins.get("gmail"), Some(McpSignIn::Waiting { url, .. })
                if url.contains("456-new"))
        })
        .await;
    });
}

/// Google says no on its own page and never comes back, so a sign-in that waits offers the other
/// client: one click closes that wait and opens the browser as the other. So does one that failed.
#[test]
fn a_sign_in_that_waits_or_failed_goes_as_the_other_client_in_a_click() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let trek = with_my_client(cx, true);
        add(&trek, cx, MAYA, &[]).await;
        connections(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.add_connected_account(Family::Google, &[], cx)
        });
        let key = new_sign_in(&trek, cx);
        let blocked = page(&trek, cx, &key).await;
        assert_eq!(blocked["client_id"], MINE);
        let said = shown(&trek, cx);
        let lets_in =
            "Blocked on Google's page? Your own client may let in only the account that made it.";
        assert!(said.iter().any(|t| t == lets_in), "{said:?}");
        let button = gpui_kit::SharedString::from(format!("mcp-new-{key}-other-client"));
        trek.click(cx, button.clone());
        // The same line goes on, as Trek, on a port of its own.
        trek.wait(cx, "the browser to be sent off again", |ws| {
            matches!(ws.mcp_sign_ins.get(&key), Some(McpSignIn::Waiting { url, .. })
                if !url.contains(MINE))
        })
        .await;
        let asked = page(&trek, cx, &key).await;
        assert_ne!(asked["state"], blocked["state"]);
        // And back: its organisation may let in only its own.
        assert_eq!(trek.read(cx, |ws, _| ws.other_client(&key)), Some(true));
        let said = shown(&trek, cx);
        let only = "Blocked on Google's page? An organisation may let in only its own client.";
        assert!(said.iter().any(|t| t == only), "{said:?}");
        allow(&trek, cx, &key, STUDIO, &[]).await;
        assert_eq!(addresses(&trek, cx), [MAYA, STUDIO]);
        let clients = google.books().clients.clone();
        assert_eq!(clients[0], MINE);
        assert_ne!(clients[1], MINE);
        // Only that sign-in: new accounts sign in as they did.
        assert!(trek.read(cx, |ws, _| ws.settings.tools.own_client_picked("google")));

        // One that failed, for the apps ticked since.
        trek.update(cx, |ws, cx| {
            ws.add_connected_account(Family::Google, &[], cx)
        });
        let key = new_sign_in(&trek, cx);
        let asked = page(&trek, cx, &key).await;
        back(cx, &asked, &[("error", "access_denied")]).await;
        trek.wait(cx, "why it failed", |ws| {
            matches!(ws.mcp_sign_ins.get(&key), Some(McpSignIn::Failed(_)))
        })
        .await;
        trek.render(cx);
        let part = |what: &str| gpui_kit::SharedString::from(format!("mcp-new-{key}-{what}"));
        for app in APPS {
            trek.click(cx, part(&format!("tick-{app}")));
            trek.render(cx);
        }
        // With none ticked there's nothing to ask for, as either.
        trek.click(cx, part("other-client"));
        assert!(trek.read(cx, |ws, _| {
            matches!(ws.mcp_sign_ins.get(&key), Some(McpSignIn::Failed(_)))
        }));
        for app in APPS.into_iter().filter(|a| *a != "googledocs") {
            trek.click(cx, part(&format!("tick-{app}")));
            trek.render(cx);
        }
        trek.click(cx, part("other-client"));
        let asked = page(&trek, cx, &key).await;
        assert_ne!(asked["client_id"], MINE);
        assert!(
            !asked["scope"].contains("auth/documents"),
            "{}",
            asked["scope"]
        );
        assert!(asked["scope"].contains("auth/gmail."));
        // It fails as Trek too: tried again, it's as Trek still, until another is picked.
        for (picked, mine) in [(None, false), (Some(true), true)] {
            let asked = page(&trek, cx, &key).await;
            back(cx, &asked, &[("error", "access_denied")]).await;
            trek.wait(cx, "why it failed", |ws| {
                matches!(ws.mcp_sign_ins.get(&key), Some(McpSignIn::Failed(_)))
            })
            .await;
            if let Some(own) = picked {
                trek.update(cx, |ws, cx| ws.pick_oauth_client("google", own, cx));
            }
            trek.update(cx, |ws, cx| ws.retry_account_sign_in(&key, None, cx));
            assert_eq!(client_of_page(&trek, cx, &key).await == MINE, mine);
        }
        trek.update(cx, |ws, cx| ws.cancel_account_sign_in(&key, cx));

        // An account that's here offers it on its own line.
        trek.update(cx, |ws, cx| ws.sign_in_connected_account("gmail", &[], cx));
        assert_eq!(client_of_page(&trek, cx, "gmail").await, MINE);
        trek.render(cx);
        trek.click(cx, "mcp-account-google-0-other-client");
        assert_ne!(client_of_page(&trek, cx, "gmail").await, MINE);
        allow(&trek, cx, "gmail", MAYA, &[]).await;
        assert_eq!(addresses(&trek, cx), [MAYA, STUDIO]);
    });
}

/// With one client there's nothing else to offer.
#[test]
fn a_sign_in_with_only_one_client_offers_no_other() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = common::open(cx);
        connections(&trek, cx);
        let waits = async |trek: &Trek, cx: &mut TestAppContext| {
            trek.update(cx, |ws, cx| {
                ws.add_connected_account(Family::Google, &[], cx)
            });
            let key = new_sign_in(trek, cx);
            page(trek, cx, &key).await;
            trek.render(cx);
            let button = gpui_kit::SharedString::from(format!("mcp-new-{key}-other-client"));
            let offered = trek.visible(cx, button);
            assert_eq!(
                offered,
                trek.read(cx, |ws, _| ws.other_client(&key)).is_some()
            );
            trek.update(cx, |ws, cx| ws.cancel_account_sign_in(&key, cx));
            offered
        };
        assert!(!waits(&trek, cx).await, "only Trek's");
        trek.update(cx, |ws, _| {
            ws.settings.tools.set_oauth_client("google", MINE)
        });
        assert!(waits(&trek, cx).await, "both");
        mcp_catalog::with_trek_clients_for_tests(false);
        assert!(!waits(&trek, cx).await, "only theirs");
    });
}

/// Google's servers list their tools to anyone, so one nobody signed in to used to reach agents
/// with tools that all fail. It's kept back, its line says so with Sign in and Remove, and signed
/// in to it's an account like the others.
#[test]
fn one_never_signed_in_isnt_handed_to_agents() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = with_my_client(cx, false);
        add(&trek, cx, MAYA, &[]).await;
        let gmail = entry("gmail");
        let again = |trek: &Trek, cx: &mut TestAppContext| {
            trek.update(cx, |ws, cx| {
                let server = gmail.another_account(&ws.settings.tools.mcp_servers);
                ws.settings.tools.mcp_servers.push(server);
                ws.save_settings(cx);
            })
        };
        let handed = |trek: &Trek, cx: &mut TestAppContext| -> Vec<String> {
            let (servers, _) = trek.update(cx, |ws, _| ws.session_mcp(&common::mock(), None));
            (servers.into_iter().map(|s| s.name))
                .filter(|n| n.starts_with("gmail"))
                .collect()
        };
        again(&trek, cx);
        assert_eq!(handed(&trek, cx), ["gmail"]);
        connections(&trek, cx);
        trek.wait(cx, "the page to have checked it", |ws| {
            matches!(ws.mcp_checks.get("gmail-2"), Some(McpCheck::NeedsSignIn(_)))
        })
        .await;
        let said = shown(&trek, cx);
        for words in ["Not signed in yet", "Agents get it once you sign in."] {
            assert!(said.iter().any(|t| t == words), "{said:?}");
        }
        // The one that's signed in has nothing to put right.
        assert!(!trek.visible(cx, "mcp-account-google-0-remove"));
        trek.click(cx, "mcp-account-google-1-remove");
        assert_eq!(addresses(&trek, cx), [MAYA]);

        again(&trek, cx);
        trek.render(cx);
        trek.click(cx, "mcp-account-google-1-sign-in");
        // Nothing made its sign-in, so it goes as new accounts do: as Trek.
        assert_ne!(client_of_page(&trek, cx, "gmail-2").await, MINE);
        assert_eq!(handed(&trek, cx), ["gmail"], "not while it waits");
        allow(&trek, cx, "gmail-2", STUDIO, &[]).await;
        assert_eq!(handed(&trek, cx), ["gmail", "gmail-2"]);

        // Signed out while an agent has it, the agent hears why it's of no use.
        let (_, key) = trek.update(cx, |ws, _| ws.session_mcp(&common::mock(), None));
        let client = trek.read(cx, |ws, _| {
            ws.ipc.as_ref().unwrap().client(&key.expect("a channel"))
        });
        trek.update(cx, |ws, _| {
            for s in &mut ws.settings.tools.mcp_servers {
                s.signed_in &= s.name != "gmail-2";
            }
        });
        let told = off_thread(cx, move || {
            client.call("remote_tools", &json!({ "server": "gmail-2" }))
        })
        .await;
        let told = told.unwrap_err().to_string();
        assert!(told.contains("gmail-2 isn't signed in"), "{told}");
    });
}

/// Any other listed server is judged by its check. After an update from an older Trek, which
/// kept nothing of it, agents still have one nobody signed in to (its vendor may let anyone in);
/// once its check finds it wants a sign-in they don't, also while it's checked again.
#[test]
fn any_other_goes_to_agents_until_its_check_says_it_wants_a_sign_in() {
    let _one = alone();
    run(async |cx| {
        let trek = with_my_client(cx, false);
        for id in ["linear", "outlook"] {
            let handed = |trek: &Trek, cx: &mut TestAppContext| {
                let (servers, _) = trek.update(cx, |ws, _| ws.session_mcp(&common::mock(), None));
                servers.iter().any(|s| s.name == id)
            };
            trek.update(cx, |ws, _| {
                ws.settings.tools.mcp_servers = vec![entry(id).server()];
            });
            assert!(handed(&trek, cx), "{id}: not judged yet");
            trek.update(cx, |ws, _| {
                assert!(ws.settings.tools.mcp_servers[0].found_open(false));
                (ws.mcp_checks).insert(id.into(), McpCheck::Checking(0));
            });
            assert!(!handed(&trek, cx), "{id}: it wants a sign-in");
            trek.update(cx, |ws, _| {
                assert!(ws.settings.tools.mcp_servers[0].found_open(true));
            });
            assert!(
                handed(&trek, cx),
                "{id}: it lets anyone in, or was signed in to"
            );
        }
    });
}

/// Removed from its row while it's being edited, the edit goes too: a server typed in after has
/// its name's field.
#[test]
fn one_removed_while_its_edited_takes_the_edit_along() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = with_my_client(cx, false);
        trek.update(cx, |ws, cx| {
            let servers = &mut ws.settings.tools.mcp_servers;
            servers.push(entry("bigquery").server());
            ws.save_settings(cx);
        });
        connections(&trek, cx);
        trek.wait(cx, "the page to have checked it", |ws| {
            matches!(
                ws.mcp_checks.get("bigquery"),
                Some(McpCheck::NeedsSignIn(_))
            )
        })
        .await;
        trek.render(cx);
        trek.click(cx, "mcp-details-0");
        trek.render(cx);
        trek.click(cx, "mcp-edit-0");
        trek.render(cx);
        assert!(trek.visible(cx, "mcp-editing"));
        trek.click(cx, "mcp-remove-0");
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.is_empty()));
        trek.click(cx, "mcp-command");
        trek.type_text(cx, "https://mcp.example.com/mcp");
        trek.render(cx);
        assert!(trek.visible(cx, "mcp-name") && trek.visible(cx, "mcp-header-row"));
    });
}

/// Google Cloud's servers have no client of Trek's: they sign in as the user's, whichever is
/// picked for Workspace's, and offer no other.
#[test]
fn google_clouds_servers_sign_in_as_the_users_client() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = common::open_with(cx, |s| {
            s.tools.mcp_servers.push(entry("bigquery").server());
            s.tools.set_oauth_client("google", MINE);
        });
        for picked in [false, true] {
            trek.update(cx, |ws, cx| ws.pick_oauth_client("google", picked, cx));
            trek.update(cx, |ws, cx| ws.sign_in_mcp_server("bigquery", cx));
            assert_eq!(client_of_page(&trek, cx, "bigquery").await, MINE);
            assert_eq!(trek.read(cx, |ws, _| ws.other_client("bigquery")), None);
            trek.update(cx, |ws, cx| ws.cancel_mcp_sign_in("bigquery", cx));
        }
        // Without one it waits for it, as before.
        trek.update(cx, |ws, cx| ws.forget_oauth_client("google", cx));
        trek.update(cx, |ws, cx| ws.sign_in_mcp_server("bigquery", cx));
        let why = trek.read(cx, |ws, _| ws.mcp_sign_ins.get("bigquery").cloned());
        assert!(
            matches!(&why, Some(McpSignIn::Failed(w)) if w.contains("client first")),
            "{why:?}"
        );
        // One given for it isn't one the user picked for their Gmail.
        trek.update(cx, |ws, cx| {
            ws.save_oauth_client("google", MINE, "", entry("bigquery"), cx, |_, _, _| {})
        });
        assert_eq!(client_of_page(&trek, cx, "bigquery").await, MINE);
        assert!(!trek.read(cx, |ws, _| ws.settings.tools.own_client_picked("google")));
    });
}

/// Removing one app leaves the account signed in, and it comes back without another trip;
/// removing the account takes its sign-in with it, and what bots had of it.
#[test]
fn removing_an_app_and_removing_an_account() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let trek = common::open(cx);
        add(&trek, cx, MAYA, &[]).await;
        add(&trek, cx, STUDIO, &[]).await;
        let key = servers(&trek, cx)[0].sign_in.clone();
        let trips = google.asked("oauth2.googleapis.com/token");
        // Off, nothing is signed out.
        trek.update(cx, |ws, cx| {
            ws.set_account_app("gmail", entry("googledocs"), false, cx)
        });
        assert!(secrets::mcp_sign_in(&key).is_some());
        // Removed altogether, the others still work.
        trek.update(cx, |ws, cx| ws.remove_mcp_server("googlesheets", cx));
        cx.run_until_parked();
        assert_eq!(servers(&trek, cx).len(), 11);
        assert!(secrets::mcp_sign_in(&key).is_some());
        trek.update(cx, |ws, cx| {
            ws.set_account_app("gmail", entry("googlesheets"), true, cx)
        });
        trek.wait(cx, "Sheets back", |ws| {
            (ws.settings.tools.mcp_servers.iter()).any(|s| s.name == "googlesheets" && s.signed_in)
        })
        .await;
        assert_eq!(
            google.asked("oauth2.googleapis.com/token"),
            trips,
            "no other trip"
        );

        trek.update(cx, |ws, cx| ws.remove_connected_account("gmail", cx));
        assert_eq!(addresses(&trek, cx), [STUDIO]);
        trek.wait_until(cx, "its sign-in to be deleted", |_, _| {
            secrets::mcp_sign_in(&key).is_none()
        })
        .await;
        let left = servers(&trek, cx)[0].sign_in.clone();
        assert!(
            secrets::mcp_sign_in(&left).is_some(),
            "the other account's stays"
        );
        assert_eq!(google.asked("revoke"), 0);
    });
}

/// An agent is told whose each mailbox is: as the server starts, and in every tool's description
/// once there are two. The names its tools go by don't change.
#[test]
fn agents_can_tell_the_accounts_apart() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = common::open(cx);
        add(&trek, cx, MAYA, &[]).await;
        let listed = async |trek: &Trek, cx: &mut TestAppContext, server: &'static str| {
            let (handed, key) = trek.update(cx, |ws, _| ws.session_mcp(&common::mock(), None));
            let mine = handed.iter().find(|s| s.name == server).unwrap().clone();
            let client = trek.read(cx, |ws, _| {
                ws.ipc.as_ref().unwrap().client(&key.expect("a channel"))
            });
            let tools = off_thread(cx, move || {
                client.call("remote_tools", &json!({ "server": server }))
            })
            .await
            .unwrap();
            (mine, tools["tools"][0]["description"].to_string())
        };
        let (one, said) = listed(&trek, cx, "gmail").await;
        assert_eq!(
            said, "\"Find things.\"",
            "the only one needs no telling apart"
        );
        let whose = |s: &trek_agents::McpServer| match &s.transport {
            McpTransport::Stdio { env, args, .. } => {
                assert!(!args.iter().any(|a| a.contains('@')), "{args:?}");
                env.iter()
                    .find(|(k, _)| k == mcp_accounts::WHOSE_ENV)
                    .map(|(_, v)| v.clone())
            }
            _ => None,
        };
        assert_eq!(whose(&one).as_deref(), Some("Gmail (maya@example.com)"));
        add(&trek, cx, STUDIO, &[]).await;
        let (one, said) = listed(&trek, cx, "gmail").await;
        assert_eq!(said, "\"Gmail (maya@example.com): Find things.\"");
        let (two, said) = listed(&trek, cx, "gmail-2").await;
        assert_eq!(said, "\"Gmail (studio@example.com): Find things.\"");
        assert_eq!(whose(&two).as_deref(), Some("Gmail (studio@example.com)"));
        assert_eq!((one.name.as_str(), two.name.as_str()), ("gmail", "gmail-2"));
    });
}

/// A phone gets the accounts beside the plain rows it always got: an app from before accounts
/// shows those, and can switch one on and off as before.
#[test]
fn a_phone_gets_the_accounts_and_an_older_one_its_rows() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = common::open(cx);
        let act = |trek: &Trek, cx: &mut TestAppContext, req: tr::ConnectionActionRequest| {
            let (reply, mut rx) = tokio::sync::oneshot::channel();
            trek.update(cx, |ws, cx| {
                ws.remote_request(tr::HostRequest::ConnectionAction { req, reply }, cx)
            });
            cx.run_until_parked();
            rx.try_recv().expect("answered")
        };
        use tr::ConnectionActionRequest as A;
        let started = act(
            &trek,
            cx,
            A::AddAccount {
                group: "google".into(),
                apps: vec![],
            },
        )
        .unwrap();
        // There from the first account's sign-in on, as on the page.
        assert!(started.groups[0].accounts.is_empty());
        assert_eq!(started.groups[0].adding.len(), 1);
        let key = new_sign_in(&trek, cx);
        // With a client of the user's own there's another to go as; it says what that's called.
        page(&trek, cx, &key).await;
        let there = |trek: &Trek, cx: &mut TestAppContext| {
            let (reply, mut rx) = tokio::sync::oneshot::channel();
            trek.update(cx, |ws, cx| {
                ws.remote_request(tr::HostRequest::Connections { reply }, cx)
            });
            cx.run_until_parked();
            rx.try_recv().expect("answered").unwrap().groups[0].adding[0].clone()
        };
        assert_eq!(there(&trek, cx).other_client, None);
        let other = || A::OtherClient { key: key.clone() };
        let err = act(&trek, cx, other()).unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::BadRequest);
        trek.update(cx, |ws, _| {
            ws.settings.tools.set_oauth_client("google", MINE)
        });
        for (label, mine) in [
            ("Use your own client instead", true),
            ("Sign in as Trek instead", false),
        ] {
            assert_eq!(there(&trek, cx).other_client.as_deref(), Some(label));
            act(&trek, cx, other()).unwrap();
            assert_eq!(client_of_page(&trek, cx, &key).await == MINE, mine);
        }
        trek.update(cx, |ws, cx| ws.forget_oauth_client("google", cx));
        allow(&trek, cx, &key, MAYA, &["googlesheets"]).await;
        let err = act(&trek, cx, other()).unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::NotFound);
        add(&trek, cx, STUDIO, &[]).await;

        let list = act(
            &trek,
            cx,
            A::AppOn {
                name: "gmail".into(),
                entry_id: "googledocs".into(),
                on: false,
            },
        )
        .unwrap();
        let [google] = list.groups.as_slice() else {
            panic!("{:?}", list.groups);
        };
        assert_eq!((google.id.as_str(), google.can_add), ("google", true));
        let titles: Vec<&str> = google.accounts.iter().map(|a| a.title.as_str()).collect();
        assert_eq!(titles, [MAYA, STUDIO]);
        let maya = &google.accounts[0];
        assert_eq!(maya.words, "Sheets was left unticked");
        let app = |id: &str| maya.apps.iter().find(|a| a.entry == id).unwrap();
        assert!(app("gmail").on && !app("googledocs").on && !app("googledocs").refused);
        assert!(app("googlesheets").refused);

        // The older app reads the same reply and knows nothing of `groups`: twelve rows, whose
        // each is in the words it has always shown.
        #[derive(serde::Deserialize)]
        struct OlderList {
            servers: Vec<tr::ConnectionRow>,
        }
        let older: OlderList =
            serde_json::from_str(&serde_json::to_string(&list).unwrap()).unwrap();
        assert_eq!(older.servers.len(), 12);
        let two = older.servers.iter().find(|s| s.name == "gmail-2").unwrap();
        assert!(two.on && two.title == "Gmail");
        let off = act(
            &trek,
            cx,
            A::SetOn {
                name: "gmail-2".into(),
                on: false,
            },
        )
        .unwrap();
        assert!(!off.servers.iter().find(|s| s.name == "gmail-2").unwrap().on);
        let studio = &off.groups[0].accounts[1];
        assert!(studio.on && !studio.apps[0].on);

        let gone = act(
            &trek,
            cx,
            A::RemoveAccount {
                name: "gmail".into(),
            },
        )
        .unwrap();
        assert_eq!(gone.servers.len(), 6);
        assert_eq!(gone.groups[0].accounts.len(), 1);
        let err = act(
            &trek,
            cx,
            A::CheckAccount {
                name: "gmail".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::NotFound);
    });
}

// ---------- signing in on the phone ----------

type Heard = tokio::sync::oneshot::Receiver<tr::HostResult<tr::PhoneSignIn>>;

/// A phone asks, as `Session` hands its message on.
fn ask(trek: &Trek, cx: &mut TestAppContext, req: tr::PhoneSignInRequest) -> Heard {
    let (reply, rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| {
        ws.remote_request(tr::HostRequest::PhoneSignIn { req, reply }, cx)
    });
    rx
}

/// What it hears, whenever that comes.
async fn heard(trek: &Trek, cx: &mut TestAppContext, rx: Heard) -> tr::HostResult<tr::PhoneSignIn> {
    let (rx, said) = (std::cell::RefCell::new(rx), std::cell::RefCell::new(None));
    trek.wait(cx, "an answer to the phone", |_| {
        let mut said = said.borrow_mut();
        if said.is_none() {
            *said = rx.borrow_mut().try_recv().ok();
        }
        said.is_some()
    })
    .await;
    said.into_inner().unwrap()
}

async fn begin(
    trek: &Trek,
    cx: &mut TestAppContext,
    ask_: tr::ConnectionActionRequest,
) -> tr::PhoneSignIn {
    let rx = ask(trek, cx, tr::PhoneSignInRequest::Begin { ask: ask_ });
    heard(trek, cx, rx).await.unwrap()
}

fn add_google() -> tr::ConnectionActionRequest {
    tr::ConnectionActionRequest::AddAccount {
        group: "google".into(),
        apps: vec![],
    }
}

/// What the page `p` asks Google for.
fn asks(p: &tr::PhoneSignInPage) -> HashMap<String, String> {
    (url::Url::parse(p.url.expose()).unwrap().query_pairs())
        .into_owned()
        .collect()
}

/// Google's page on the phone: `who` is picked, every box but `without`'s is ticked, and the
/// phone's own port gets this.
fn answer_as(p: &tr::PhoneSignInPage, who: &str, without: &[&str]) -> tr::Secret {
    let asked = asks(p);
    let scope: Vec<&str> = (asked["scope"].split(' '))
        .filter(|s| !without.iter().any(|app| s.contains(boxes_of(app))))
        .collect();
    let code = json!({ "email": who, "scope": scope.join(" ") }).to_string();
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("state", &asked["state"])
        .append_pair("code", &code)
        .finish();
    tr::Secret::new(query)
}

async fn finish(
    trek: &Trek,
    cx: &mut TestAppContext,
    attempt: u64,
    answer: tr::Secret,
) -> tr::HostResult<tr::PhoneSignIn> {
    let rx = ask(trek, cx, tr::PhoneSignInRequest::Finish { attempt, answer });
    heard(trek, cx, rx).await
}

/// Add account on the phone: it gets Google's page and the address that comes back to it, this
/// computer's browser opens nothing, and the phone's answer is the account. Then one more
/// permission for it, its sign-in again as somebody else, and an app left unticked: each in the
/// words this computer has for them.
#[test]
fn a_phone_signs_in_to_google_without_this_computers_browser() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let trek = common::open(cx);
        use tr::ConnectionActionRequest as A;

        let began = begin(&trek, cx, add_google()).await;
        let page = began.page.expect("the page, for the phone to open");
        assert_eq!(cx.opened_url(), None, "nothing opens here");
        let asked = asks(&page);
        assert!(
            page.url
                .expose()
                .contains("/accounts.google.com/o/oauth2/v2/auth?")
        );
        assert_eq!(asked["redirect_uri"], page.redirect);
        assert!(
            page.redirect.starts_with("http://127.0.0.1:") && page.redirect.ends_with("/callback")
        );
        // Nothing that proves who asks is in it.
        assert!(!asked.contains_key("code_verifier") && !asked.contains_key("client_secret"));
        let [adding] = began.connections.groups[0].adding.as_slice() else {
            panic!("{:?}", began.connections.groups);
        };
        assert_eq!(adding.words, "Signing in on your iPhone or iPad");
        // The address isn't with the connections, which every paired device can read.
        assert_eq!(adding.sign_in, None);
        connections(&trek, cx);
        let here = shown(&trek, cx);
        assert!(
            (here.iter()).any(|s| s == "Signing in on your iPhone or iPad"),
            "{here:?}"
        );

        // Another sign-in's answer changes nothing, and nor does one for another try.
        let stray = tr::Secret::new("code=x&state=someone-elses");
        let refused = finish(&trek, cx, page.attempt, stray).await.unwrap_err();
        assert_eq!(refused.message, "That came from another sign-in.");
        let refused = finish(&trek, cx, page.attempt + 99, answer_as(&page, MAYA, &[])).await;
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::NotFound);

        // Twice at once: the second is refused, and the first is the sign-in.
        let first = ask(
            &trek,
            cx,
            tr::PhoneSignInRequest::Finish {
                attempt: page.attempt,
                answer: answer_as(&page, MAYA, &[]),
            },
        );
        let again = finish(&trek, cx, page.attempt, answer_as(&page, CLUB, &[])).await;
        assert!(again.is_err());
        let done = heard(&trek, cx, first).await.unwrap();
        assert_eq!((done.why, done.page), (None, None));
        assert_eq!(done.connections.groups[0].accounts[0].title, MAYA);
        assert_eq!(addresses(&trek, cx), [MAYA]);
        assert_eq!(google.asked("/token"), 1);
        // It's over: the same answer once more finds nothing.
        let late = finish(&trek, cx, page.attempt, answer_as(&page, MAYA, &[])).await;
        assert_eq!(
            late.unwrap_err().message,
            "That sign-in is over. Start it again."
        );

        // Somebody else's account: theirs isn't taken, and this one's stays.
        let began = begin(
            &trek,
            cx,
            A::AccountSignIn {
                name: "gmail".into(),
            },
        )
        .await;
        let page = began.page.unwrap();
        assert_eq!(asks(&page)["login_hint"], MAYA);
        let wrong = finish(&trek, cx, page.attempt, answer_as(&page, STUDIO, &[])).await;
        let why = wrong.unwrap().why.unwrap();
        assert!(
            why.starts_with(&format!("You picked {STUDIO} in the browser")),
            "{why}"
        );
        assert_eq!(addresses(&trek, cx), [MAYA]);

        // Another account with Sheets left unticked, then Sheets asked for from its switch.
        let page = begin(&trek, cx, add_google()).await.page.unwrap();
        let done = finish(
            &trek,
            cx,
            page.attempt,
            answer_as(&page, CLUB, &["googlesheets"]),
        )
        .await
        .unwrap();
        let club = &done.connections.groups[0].accounts[1];
        assert_eq!(
            (club.title.as_str(), club.words.as_str()),
            (CLUB, "Sheets was left unticked")
        );
        let sheets = A::AppOn {
            name: club.name.clone(),
            entry_id: "googlesheets".into(),
            on: true,
        };
        let page = begin(&trek, cx, sheets.clone()).await.page.unwrap();
        let done = finish(&trek, cx, page.attempt, answer_as(&page, CLUB, &[]))
            .await
            .unwrap();
        let sheets_on = |c: &tr::ConnectionsList| {
            let app = c.groups[0].accounts[1].apps.iter();
            app.clone().any(|a| a.entry == "googlesheets" && a.on)
        };
        assert!(sheets_on(&done.connections));
        // Off and on again: the sign-in covers it now, so no page.
        trek.update(cx, |ws, cx| {
            ws.set_account_app("gmail-2", entry("googlesheets"), false, cx)
        });
        let on = begin(&trek, cx, sheets).await;
        assert!(on.page.is_none() && on.why.is_none() && sheets_on(&on.connections));
        assert_eq!(cx.opened_url(), None, "and all along nothing opened here");
    });
}

/// The ways it ends without a sign-in: closed on the phone, declined there, given up here, its
/// port taken there (which starts it over at another), and one begun again in its place.
#[test]
fn a_sign_in_on_the_phone_can_end_early_or_start_over() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let trek = common::open(cx);
        use tr::PhoneSignInRequest as P;
        let busy = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.mcp_sign_ins.values().any(McpSignIn::busy))
        };

        // Closed.
        let page = begin(&trek, cx, add_google()).await.page.unwrap();
        let rx = ask(
            &trek,
            cx,
            P::Cancel {
                attempt: page.attempt,
            },
        );
        let after = heard(&trek, cx, rx).await.unwrap();
        assert!(after.connections.groups.is_empty() && !busy(&trek, cx));
        let late = finish(&trek, cx, page.attempt, answer_as(&page, MAYA, &[])).await;
        assert_eq!(late.unwrap_err().code, tr::ErrorCode::NotFound);
        assert_eq!(google.asked("/token"), 0);

        // Declined on Google's page.
        let page = begin(&trek, cx, add_google()).await.page.unwrap();
        let no = format!("error=access_denied&state={}", asks(&page)["state"]);
        let said = finish(&trek, cx, page.attempt, tr::Secret::new(no)).await;
        let said = said.unwrap();
        assert_eq!(said.why.as_deref(), Some("It was declined in the browser."));
        let key = said.connections.groups[0].adding[0].key.clone();

        // Tried again from the row, with the port taken on the phone: the same, at another.
        let retry = tr::ConnectionActionRequest::RetryAccount { key };
        let first = begin(&trek, cx, retry).await.page.unwrap();
        let rx = ask(
            &trek,
            cx,
            P::AnotherPort {
                attempt: first.attempt,
            },
        );
        let second = heard(&trek, cx, rx).await.unwrap().page.unwrap();
        assert_ne!(first.redirect, second.redirect);
        assert_ne!(asks(&first)["state"], asks(&second)["state"]);
        let old = finish(&trek, cx, first.attempt, answer_as(&first, MAYA, &[])).await;
        assert!(old.is_err(), "the one before is over");

        // That one taken there as well: it keeps off both, and no other sign-in does.
        let rx = ask(
            &trek,
            cx,
            P::AnotherPort {
                attempt: second.attempt,
            },
        );
        let third = heard(&trek, cx, rx).await.unwrap().page.unwrap();
        let port = |page: &tr::PhoneSignInPage| -> u16 {
            let back = page.redirect.strip_prefix("http://127.0.0.1:").unwrap();
            back.split('/').next().unwrap().parse().unwrap()
        };
        let both = vec![port(&first), port(&second)];
        assert!(!both.contains(&port(&third)));
        let kept_off = |trek: &Trek, cx: &TestAppContext, page: &tr::PhoneSignInPage| {
            trek.read(cx, |ws, _| ws.ports_kept_off(page.attempt))
        };
        assert_eq!(kept_off(&trek, cx, &third), (both, vec![]));
        let second = third;

        // Given up here while the phone's page is open and its answer is on its way.
        let key = new_sign_in(&trek, cx);
        trek.update(cx, |ws, cx| ws.cancel_account_sign_in(&key, cx));
        let gone = finish(&trek, cx, second.attempt, answer_as(&second, MAYA, &[])).await;
        assert_eq!(gone.unwrap_err().code, tr::ErrorCode::NotFound);
        assert!(addresses(&trek, cx).is_empty());

        // An account's sign-in begun twice (the app was closed on its page): the last has it.
        add(&trek, cx, MAYA, &[]).await;
        let again = || tr::ConnectionActionRequest::AccountSignIn {
            name: "gmail".into(),
        };
        let left = begin(&trek, cx, again()).await.page.unwrap();
        let page = begin(&trek, cx, again()).await.page.unwrap();
        assert_eq!(kept_off(&trek, cx, &page), (vec![], vec![]));
        assert!(
            finish(&trek, cx, left.attempt, answer_as(&left, MAYA, &[]))
                .await
                .is_err()
        );
        let done = finish(&trek, cx, page.attempt, answer_as(&page, MAYA, &[])).await;
        assert_eq!(done.unwrap().why, None);

        // One open in this computer's browser isn't taken over.
        trek.update(cx, |ws, cx| ws.sign_in_connected_account("gmail", &[], cx));
        let rx = ask(&trek, cx, P::Begin { ask: again() });
        let refused = heard(&trek, cx, rx).await.unwrap_err();
        assert_eq!(refused.code, tr::ErrorCode::Conflict);
        trek.update(cx, |ws, cx| ws.cancel_mcp_sign_in("gmail", cx));

        // And what signs in to nothing begins nothing.
        let remove = tr::ConnectionActionRequest::RemoveAccount {
            name: "gmail".into(),
        };
        let rx = ask(&trek, cx, P::Begin { ask: remove });
        assert!(heard(&trek, cx, rx).await.is_err());
        assert_eq!(addresses(&trek, cx), [MAYA]);
    });
}

/// What happens around a sign-in on a phone, and what doesn't: an app that's only switched on
/// leaves it be, given up with its code on the way it says so, and a phone that's gone leaves
/// nothing waiting for it.
#[test]
fn a_sign_in_on_the_phone_is_its_own() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        let trek = common::open(cx);
        use tr::ConnectionActionRequest as A;
        use tr::PhoneSignInRequest as P;
        add(&trek, cx, MAYA, &[]).await;
        let again = || A::AccountSignIn {
            name: "gmail".into(),
        };

        // Sheets is the account's already, whichever way it's switched on.
        let page = begin(&trek, cx, again()).await.page.unwrap();
        let sheets = (servers(&trek, cx).iter())
            .find(|s| s.name.starts_with("googlesheets"))
            .unwrap()
            .name
            .clone();
        for on in [
            A::AppOn {
                name: "gmail".into(),
                entry_id: "googlesheets".into(),
                on: true,
            },
            A::SetOn {
                name: sheets,
                on: true,
            },
        ] {
            assert_eq!(begin(&trek, cx, on).await.page, None);
        }
        let done = finish(&trek, cx, page.attempt, answer_as(&page, MAYA, &[])).await;
        assert_eq!(done.unwrap().why, None, "the one under way goes on");

        // Given up here with the phone's code on its way: Google says nothing of the code until
        // it has been, or on a busy machine the sign-in is over first.
        let page = begin(&trek, cx, again()).await.page.unwrap();
        let rx = {
            let _google_waits = google.books();
            let finish = P::Finish {
                attempt: page.attempt,
                answer: answer_as(&page, MAYA, &[]),
            };
            let rx = ask(&trek, cx, finish);
            trek.update(cx, |ws, cx| ws.cancel_mcp_sign_in("gmail", cx));
            rx
        };
        let said = heard(&trek, cx, rx).await.unwrap();
        assert_eq!(said.why.as_deref(), Some("The sign-in was cancelled."));

        // The same account added once more is the one there is: signed in, not given up.
        let page = begin(&trek, cx, add_google()).await.page.unwrap();
        let done = finish(&trek, cx, page.attempt, answer_as(&page, MAYA, &[])).await;
        assert_eq!(done.unwrap().why, None);
        assert_eq!(addresses(&trek, cx), [MAYA]);

        // The phone went before its page came: nothing is left waiting for it.
        let (reply, rx) = tokio::sync::oneshot::channel();
        drop(rx);
        let req = P::Begin { ask: again() };
        trek.update(cx, |ws, cx| {
            ws.remote_request(tr::HostRequest::PhoneSignIn { req, reply }, cx);
            assert!(ws.mcp_sign_ins.values().any(McpSignIn::busy));
        });
        trek.wait(cx, "the sign-in to be given up", |ws| {
            !ws.mcp_sign_ins.values().any(McpSignIn::busy)
        })
        .await;
    });
}

/// A listed server that turns out to want a sign-in is kept back from agents while its page is
/// open on the phone, as it is while this computer's browser has it.
#[test]
fn one_whose_page_is_on_the_phone_is_known_to_want_a_sign_in() {
    let _one = alone();
    run(async |cx| {
        let google = Google::open();
        google.books.lock().unwrap().registers = true;
        stand_in::another(Some("mcp.linear.app"));
        let trek = common::open_with(cx, |s| {
            s.tools.mcp_servers.push(entry("linear").server());
        });
        assert!(!servers(&trek, cx)[0].needs_sign_in(), "not known yet");
        let sign_in = tr::ConnectionActionRequest::SignIn {
            name: "linear".into(),
        };
        let page = begin(&trek, cx, sign_in).await.page.expect("its page");
        assert_eq!(asks(&page)["client_id"], "registered");
        assert!(servers(&trek, cx)[0].needs_sign_in());
        // Closed there, it still does.
        let attempt = page.attempt;
        let rx = ask(&trek, cx, tr::PhoneSignInRequest::Cancel { attempt });
        assert!(heard(&trek, cx, rx).await.is_ok());
        assert!(servers(&trek, cx)[0].needs_sign_in());
    });
}

/// With the user's own client given from the phone, its sign-in's page is the phone's too, once
/// the client is kept; an app that needs no sign-in has no page.
#[test]
fn a_client_or_an_app_added_on_the_phone_signs_in_there() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = common::open(cx);
        let client = tr::ConnectionActionRequest::SetClient {
            vendor: "google".into(),
            entry_id: "gmail".into(),
            client_id: "an-own-client".into(),
            client_secret: tr::Secret::new("an-own-secret"),
        };
        let page = begin(&trek, cx, client).await.page.expect("its page");
        assert_eq!(asks(&page)["client_id"], "an-own-client");
        assert!(!page.url.expose().contains("an-own-secret"));
        let done = finish(&trek, cx, page.attempt, answer_as(&page, MAYA, &[])).await;
        assert_eq!(done.unwrap().why, None);
        assert_eq!(servers(&trek, cx)[0].name, "gmail");
        assert_eq!(cx.opened_url(), None);
    });
}

/// Google's page turned the client away, which only the person sees, so they close it: the row
/// stays, as failed, and offers the other client. That one's page opens on the phone too.
#[test]
fn a_page_closed_on_the_phone_offers_the_other_client() {
    let _one = alone();
    run(async |cx| {
        let _google = Google::open();
        let trek = with_my_client(cx, true);
        use tr::PhoneSignInRequest as P;
        let page = begin(&trek, cx, add_google()).await.page.unwrap();
        assert_eq!(asks(&page)["client_id"], MINE);
        let attempt = page.attempt;
        let rx = ask(&trek, cx, P::Cancel { attempt });
        let closed = heard(&trek, cx, rx).await.unwrap();
        assert_eq!(closed.why, None, "they closed it themselves");
        let row = closed.connections.groups[0].adding[0].clone();
        assert!(row.failed);
        assert_eq!(row.other_client.as_deref(), Some("Sign in as Trek instead"));

        let other = tr::ConnectionActionRequest::OtherClient { key: row.key };
        let page = begin(&trek, cx, other).await.page.unwrap();
        assert_ne!(asks(&page)["client_id"], MINE);
        let done = finish(&trek, cx, page.attempt, answer_as(&page, MAYA, &[])).await;
        assert_eq!(done.unwrap().why, None);
        assert_eq!(addresses(&trek, cx), [MAYA]);
    });
}
