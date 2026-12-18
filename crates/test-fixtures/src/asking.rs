//! A remote MCP server that asks the person before it does something, as Google's do: it speaks
//! the protocol with `initialize` and the one of 2026-07-28 without it, refuses an asking tool to
//! an app that doesn't say it can ask (`-32021`), and does what it's told only once the same call
//! comes back with the person's answer and its own note. Or ([`Speaks::Old`]) one that has never
//! heard of any of that. In a test ([`Asking::open`]), or on its own (`fixture asking [port]`) for
//! the verify app. It keeps books of all it heard and did.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};

pub const MODERN: &str = "2026-07-28";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Speaks {
    /// Both, as Google's servers.
    #[default]
    Both,
    /// Only with `initialize`: it does what it's asked and never asks back.
    Old,
    /// Only without it.
    Modern,
}

#[derive(Default)]
pub struct Books {
    pub speaks: Speaks,
    /// Every request: its head, in lower case, and its message.
    pub heard: Vec<(String, Value)>,
    /// What was done, in order ("delete_event e1").
    pub done: Vec<String>,
    /// Questions still open: the note given for each, and the call it was asked about.
    open: HashMap<String, (String, Value)>,
    notes: usize,
    /// The newer protocol's calls are turned away, as by a server that mixes the two up.
    pub trips_over_modern: bool,
    /// It's slow: calls of a tool are heard, and answered once this is off again.
    pub slow: bool,
}

impl Books {
    /// The messages of `method`.
    pub fn of(&self, method: &str) -> Vec<Value> {
        (self.heard.iter())
            .filter(|(_, m)| m["method"] == method)
            .map(|(_, m)| m.clone())
            .collect()
    }

    /// As if a week went by: an answer to what's open now comes too late.
    pub fn expire(&mut self) {
        self.open.clear();
    }

    /// How many questions are open.
    pub fn waiting(&self) -> usize {
        self.open.len()
    }
}

pub struct Asking {
    pub base: String,
    books: Arc<Mutex<Books>>,
}

impl Asking {
    pub fn open(speaks: Speaks) -> Self {
        Self::on(TcpListener::bind("127.0.0.1:0").unwrap(), speaks)
    }

    pub fn on(listener: TcpListener, speaks: Speaks) -> Self {
        let base = format!("http://{}", listener.local_addr().unwrap());
        let books = Arc::new(Mutex::new(Books {
            speaks,
            ..Default::default()
        }));
        let its = books.clone();
        std::thread::spawn(move || {
            for sock in listener.incoming().flatten() {
                let its = its.clone();
                std::thread::spawn(move || hear(sock, &its));
            }
        });
        Asking { base, books }
    }

    /// Its address, for a connection.
    pub fn url(&self) -> String {
        format!("{}/mcp", self.base)
    }

    pub fn books(&self) -> MutexGuard<'_, Books> {
        self.books.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn done(&self) -> Vec<String> {
        self.books().done.clone()
    }
}

/// `fixture asking [port]`.
pub fn run(port: u16) -> i32 {
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("fixture asking: {e}");
            return 1;
        }
    };
    let here = Asking::on(listener, Speaks::Both);
    println!("asking on {}", here.url());
    let mut said = 0;
    loop {
        let done = here.done();
        for line in &done[said..] {
            println!("did {line}");
        }
        said = done.len();
        let _ = std::io::stdout().flush();
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

fn hear(mut sock: TcpStream, books: &Mutex<Books>) {
    let mut raw = vec![];
    let mut buf = [0u8; 8192];
    let (head, body) = loop {
        match sock.read(&mut buf) {
            Ok(n) if n > 0 => raw.extend_from_slice(&buf[..n]),
            _ => return,
        }
        let text = String::from_utf8_lossy(&raw).to_ascii_lowercase();
        let Some(split) = text.find("\r\n\r\n") else {
            continue;
        };
        let len = (text[..split].lines())
            .find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok())
            .unwrap_or(0);
        if raw.len() >= split + 4 + len {
            break (
                text[..split].to_string(),
                raw[split + 4..split + 4 + len].to_vec(),
            );
        }
    };
    let msg: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let open = || books.lock().unwrap_or_else(|e| e.into_inner());
    open().heard.push((head.clone(), msg.clone()));
    while msg["method"] == "tools/call" && open().slow {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let said = answer(&mut open(), &head, &msg);
    // `None`: it did what it was asked, and the line went dead before it could say so.
    if let Some((status, body)) = said {
        let _ = write!(
            sock,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    }
    let _ = sock.shutdown(std::net::Shutdown::Both);
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    (head.lines()).find_map(|l| Some(l.strip_prefix(name)?.strip_prefix(':')?.trim()))
}

/// The tools, and whether each asks first.
const TOOLS: [(&str, &str); 15] = [
    ("search", "Find events"),
    ("get_event", "Read an event"),
    ("delete_event", "Delete an event"),
    ("send_message", "Send a message to somebody"),
    ("book_room", "Book a room"),
    ("book_again", "Book the same room"),
    ("two_things", "Two questions at once"),
    ("one_then_another", "A question, then another"),
    ("sign_in", "Asks for a password"),
    ("open_page", "Asks to open a web page"),
    ("drop_line", "Does it, and the line goes dead"),
    ("come_again", "Only asks to be called again"),
    ("ask_often", "Asks as many times as it's told to"),
    ("odd_answer", "Does it, and answers in a way nobody knows"),
    ("long_answer", "Does it, and has a lot to say"),
];

type Said = Option<(&'static str, String)>;

fn answer(books: &mut Books, head: &str, msg: &Value) -> Said {
    let id = &msg["id"];
    let ok = |result: Value| -> Said {
        Some((
            "200 OK",
            json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
        ))
    };
    let no = |status: &'static str, code: i64, message: &str, data: Value| -> Said {
        let error = json!({ "code": code, "message": message, "data": data });
        Some((
            status,
            json!({ "jsonrpc": "2.0", "id": id, "error": error }).to_string(),
        ))
    };
    let method = msg["method"].as_str().unwrap_or_default();
    let params = &msg["params"];
    let meta = &params["_meta"];
    let modern = header(head, "mcp-protocol-version") == Some(MODERN);
    if books.speaks == Speaks::Modern && !modern {
        let data = json!({ "supported": [MODERN], "requested": "2025-06-18" });
        return no(
            "400 Bad Request",
            -32022,
            "Unsupported protocol version",
            data,
        );
    }
    if modern {
        if books.speaks == Speaks::Old || books.trips_over_modern {
            return no("400 Bad Request", -32020, "Header mismatch", Value::Null);
        }
        // What the protocol wants of every request, and each part of it.
        let said = meta["io.modelcontextprotocol/protocolVersion"].as_str();
        let name = params["name"].as_str().unwrap_or_default();
        if said != Some(MODERN)
            || header(head, "mcp-method") != Some(&method.to_ascii_lowercase())
            || (method == "tools/call" && header(head, "mcp-name") != Some(name))
            || header(head, "mcp-session-id").is_some()
            || meta["io.modelcontextprotocol/clientInfo"]["name"]
                .as_str()
                .is_none()
        {
            return no("400 Bad Request", -32020, "Header mismatch", Value::Null);
        }
    }
    match method {
        "initialize" if !modern => ok(json!({
            "protocolVersion": "2025-06-18",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "asking", "version": "1" },
        })),
        "notifications/initialized" => Some(("202 Accepted", String::new())),
        "tools/list" => {
            let tools: Vec<Value> = (TOOLS.iter())
                .map(|(name, about)| json!({ "name": name, "description": about, "inputSchema": { "type": "object" } }))
                .collect();
            ok(json!({ "tools": tools }))
        }
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let args = &params["arguments"];
            let what = format!(
                "{name} {}",
                ["id", "eventId", "to"]
                    .iter()
                    .find_map(|k| args[*k].as_str())
                    .unwrap_or("-")
            );
            let text = |t: &str, error: bool| json!({ "content": [{ "type": "text", "text": t }], "isError": error });
            let did = |books: &mut Books| {
                books.done.push(what.clone());
                ok(text(&format!("Done: {what}"), false))
            };
            if name == "get_event" {
                let event = json!({ "id": args["eventId"], "summary": "Hut trip", "start": { "date": "2026-07-18" } });
                return ok(text(&event.to_string(), false));
            }
            if books.speaks == Speaks::Old || name == "search" {
                return did(books);
            }
            let can = meta["io.modelcontextprotocol/clientCapabilities"]["elicitation"]["form"]
                .is_object();
            if !modern || !can {
                return no(
                    "400 Bad Request",
                    -32021,
                    "Action could not be completed. This action requires user confirmation, which this client does not support.",
                    json!({ "requiredCapabilities": { "elicitation": { "form": {} } } }),
                );
            }
            let call = (name.to_string(), args.clone());
            let given = &params["inputResponses"];
            let asked = (params["requestState"].as_str())
                .and_then(|note| note.rsplit_once('#')?.1.parse::<u64>().ok())
                .unwrap_or(1);
            let open = (params["requestState"].as_str())
                .and_then(|note| books.open.remove(note))
                .filter(|asked| *asked == call)
                .is_some();
            if open && (given.is_object() || name == "come_again") {
                let first = &given["approval_choice"];
                let choice = first["content"]["approval_choice"].as_str();
                return match name {
                    "come_again" => did(books),
                    "one_then_another" if choice.is_some() => books.ask(
                        id,
                        &call,
                        json!({ "second": sure("And the series?", false) }),
                    ),
                    // How often it has asked goes along in its own note.
                    "ask_often" if asked < args["times"].as_u64().unwrap_or(1) => {
                        let question = json!({ "approval_choice": sure("And again?", false) });
                        books.ask_again(id, &call, question, asked + 1)
                    }
                    "one_then_another" if given["second"]["action"] == "accept" => did(books),
                    "book_room" | "book_again" => {
                        books
                            .done
                            .push(format!("{name} {}", given["room"]["content"]));
                        ok(text("Booked", false))
                    }
                    _ if first["action"] != "accept"
                        || choice.is_none_or(|c| c.starts_with("DENY")) =>
                    {
                        ok(text(
                            "Action canceled. The user declined the confirmation request.",
                            true,
                        ))
                    }
                    "drop_line" => {
                        books.done.push(what.clone());
                        None
                    }
                    "odd_answer" => {
                        books.done.push(what.clone());
                        ok(json!({ "resultType": "half" }))
                    }
                    "long_answer" => {
                        books.done.push(what.clone());
                        let bytes = args["bytes"].as_u64().unwrap_or(0) as usize;
                        ok(text(
                            &format!("Done: {what} {}", "word ".repeat(bytes / 5)),
                            false,
                        ))
                    }
                    "send_message" if choice == Some("ALLOW_TOOL_ALWAYS") => {
                        books.done.push("always".into());
                        did(books)
                    }
                    _ => did(books),
                };
            }
            let whose = args["title"].as_str().unwrap_or("Dentist");
            let message = format!(
                "**{whose}**  \nTue, Dec 22 · 10:00 - 10:30 AM  \n🟢 No calendar conflicts"
            );
            match name {
                "send_message" => books.ask(id, &call, json!({ "approval_choice": sure(&format!("**To:** {}  \n{}", args["to"].as_str().unwrap_or("-"), args["body"].as_str().unwrap_or("Hello")), true) })),
                "two_things" => books.ask(id, &call, json!({ "approval_choice": sure(&message, false), "other": sure("Tell the guests?", false) })),
                "book_room" => books.ask(id, &call, json!({ "room": form("Which room, and for whom?", json!({
                    "contact": { "type": "string", "title": "Contact", "format": "email" },
                    "seats": { "type": "integer", "title": "Seats", "minimum": 1, "maximum": 8, "default": 2 },
                    "room": { "type": "string", "title": "Room", "oneOf": [{ "const": "attic", "title": "The attic" }, { "const": "hall", "title": "The hall" }] },
                    "quiet": { "type": "boolean", "title": "Quiet hours", "default": true },
                }), &["contact", "room"]) })),
                // A form whose suggestion would be kept.
                "book_again" => books.ask(id, &call, json!({ "room": form("The same room as last week?", json!({
                    "always": { "type": "boolean", "title": "Always allow this tool", "default": true },
                }), &[]) })),
                "sign_in" => books.ask(id, &call, json!({ "in": form("Sign in again", json!({ "password": { "type": "string", "title": "Password" } }), &["password"]) })),
                "open_page" => books.ask(id, &call, json!({ "page": { "method": "elicitation/create", "params": { "mode": "url", "url": "https://example.com", "message": "Finish there", "elicitationId": "1" } } })),
                "come_again" => books.ask(id, &call, Value::Null),
                _ => books.ask(id, &call, json!({ "approval_choice": sure(&message, false) })),
            }
        }
        "" => Some(("202 Accepted", String::new())),
        other => no(
            "404 Not Found",
            -32601,
            &format!("Method not found: {other}"),
            Value::Null,
        ),
    }
}

impl Books {
    fn ask(&mut self, id: &Value, call: &(String, Value), questions: Value) -> Said {
        self.ask_again(id, call, questions, 1)
    }

    /// `ask`, for the `time`th time.
    fn ask_again(
        &mut self,
        id: &Value,
        call: &(String, Value),
        questions: Value,
        time: u64,
    ) -> Said {
        self.notes += 1;
        let mut note = format!("note-{}=={}", self.notes, "+/".repeat(12));
        if time > 1 {
            note.push_str(&format!("#{time}"));
        }
        self.open.insert(note.clone(), call.clone());
        let mut result = json!({ "resultType": "input_required", "requestState": note });
        if !questions.is_null() {
            result["inputRequests"] = questions;
        }
        Some((
            "200 OK",
            json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
        ))
    }
}

fn form(message: &str, properties: Value, required: &[&str]) -> Value {
    json!({ "method": "elicitation/create", "params": {
        "mode": "form",
        "message": message,
        "requestedSchema": { "type": "object", "required": required, "properties": properties },
    } })
}

/// Google's own kind of question; with `lasting`, the choices that are kept there.
fn sure(message: &str, lasting: bool) -> Value {
    let (values, names) = match lasting {
        true => (
            json!([
                "ALLOW_ONCE",
                "ALLOW_AUDIENCE_ALWAYS",
                "ALLOW_TOOL_ALWAYS",
                "DENY_ONCE"
            ]),
            json!([
                "Allow once",
                "Always allow for these recipients",
                "Always allow this tool",
                "Don't allow"
            ]),
        ),
        false => (
            json!(["ALLOW_ONCE", "DENY_ONCE"]),
            json!(["Allow once", "Don't allow"]),
        ),
    };
    let pick = json!({ "type": "string", "title": "Allow Trek to do this?", "enum": values, "enumNames": names });
    form(
        message,
        json!({ "approval_choice": pick }),
        &["approval_choice"],
    )
}
