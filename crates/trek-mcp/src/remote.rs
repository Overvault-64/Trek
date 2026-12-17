//! `trek-mcp remote <name>`: a remote MCP server of the user's, through the Trek that started
//! the agent. The agent's `tools/list` and `tools/call` are passed to Trek over its local
//! channel (`trek_ipc::remote`), and Trek asks the server itself: with the sign-in the user did
//! in Trek's settings, which never leaves Trek, and without the tools they switched off.

use crate::rpc;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead as _, Write as _};
use std::sync::{Arc, Mutex};
use trek_core::mcp_accounts;

const NO_TREK: &str =
    "This server works only in agents that Trek started (Trek's connection details are missing).";

/// Ask Trek: `method` of `trek_ipc::remote`, with its parameters.
type Trek<'a> = &'a (dyn Fn(&str, &Value) -> Result<Value, String> + Sync);

/// The tool calls under way, by the agent's ids for them, each with what gives it up once it's
/// on its way to Trek.
#[derive(Default)]
struct Calls(Mutex<HashMap<String, Option<trek_ipc::Handle>>>);

impl Calls {
    fn all(&self) -> std::sync::MutexGuard<'_, HashMap<String, Option<trek_ipc::Handle>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The agent gave call `id` up: Trek hears it by its connection closing, and takes back what
    /// it was asking the person.
    fn give_up(&self, id: &Value) {
        if let Some(Some(handle)) = self.all().remove(&id.to_string()) {
            let _ = handle.shutdown();
        }
    }

    /// Ask Trek for call `id`, unless it's been given up.
    fn ask(
        &self,
        id: &Value,
        client: &trek_ipc::Client,
        method: &str,
        params: &Value,
    ) -> Result<Value, String> {
        let mut conn = client.connect()?;
        match self.all().get_mut(&id.to_string()) {
            Some(handle) => *handle = conn.handle().ok(),
            None => return Err("The call was given up.".into()),
        }
        conn.call(method, params)
    }
}

/// The answer to one message from the agent (`None`: a notification, or a reply of its own).
/// `whose`: the account the server is signed in to, where that's known.
fn handle(server: &str, whose: Option<&str>, msg: &Value, trek: Trek) -> Option<Value> {
    let obj = msg.as_object()?;
    let method = obj.get("method").and_then(Value::as_str)?;
    // Notifications have no id, and get no answer.
    let id = obj.get("id")?.clone();
    let params = obj.get("params").cloned().unwrap_or(Value::Null);
    let named = json!({ "server": server });
    let outcome: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let mut hello = json!({
                "protocolVersion": rpc::negotiate_version(params.get("protocolVersion").and_then(Value::as_str)),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": server, "version": env!("CARGO_PKG_VERSION") },
            });
            if let Some(whose) = whose {
                hello["serverInfo"]["title"] = whose.into();
                hello["instructions"] = mcp_accounts::told(whose).into();
            }
            Ok(hello)
        }
        "ping" => Ok(json!({})),
        // A server that can't be listed is one the agent should hear about, not one with no
        // tools: the error says why (signed out, unreachable).
        "tools/list" => trek(trek_ipc::remote::TOOLS, &named)
            .and_then(trek_ipc::remote::answer)
            .map_err(|e| (-32000, e)),
        "tools/call" => match params.get("name").and_then(Value::as_str) {
            None => Err((
                rpc::INVALID_PARAMS,
                "tools/call requires params.name".to_string(),
            )),
            Some(name) => {
                let asked = json!({
                    "server": server,
                    "name": name,
                    "arguments": params.get("arguments").cloned().unwrap_or_else(|| json!({})),
                });
                // Whatever went wrong on the way is the tool's answer, for the model to read.
                Ok(trek(trek_ipc::remote::CALL, &asked)
                    .and_then(trek_ipc::remote::answer)
                    .unwrap_or_else(|e| json!({ "content": [rpc::text(e)], "isError": true })))
            }
        },
        "resources/list" => Ok(json!({ "resources": [] })),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        other => Err((rpc::METHOD_NOT_FOUND, format!("Method not found: {other}"))),
    };
    Some(match outcome {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => rpc::error_response(id, code, &message),
    })
}

/// Serve stdin/stdout for server `name`, each tool call on a thread of its own (an agent may
/// make several at once, and one can take minutes).
pub fn serve(name: String) {
    eprintln!(
        "trek-mcp {} (remote {name}) ready on stdio",
        env!("CARGO_PKG_VERSION")
    );
    let whose = (std::env::var(mcp_accounts::WHOSE_ENV).ok()).filter(|w| !w.trim().is_empty());
    let client = Arc::new(trek_ipc::Client::from_env());
    let calls = Arc::new(Calls::default());
    let trek = |method: &str, params: &Value| match client.as_ref() {
        Some(client) => client.call(method, params),
        None => Err(NO_TREK.to_string()),
    };
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let write = |out: &Mutex<std::io::Stdout>, v: &Value| {
        let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
        writeln!(o, "{v}").and_then(|_| o.flush()).is_ok()
    };
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(msg) => msg,
            Err(e) => {
                let said = rpc::error_response(
                    Value::Null,
                    rpc::PARSE_ERROR,
                    &format!("Parse error: {e}"),
                );
                if !write(&out, &said) {
                    break;
                }
                continue;
            }
        };
        if msg["method"] == "tools/call" {
            let (name, client, out) = (name.clone(), client.clone(), out.clone());
            let (calls, id) = (calls.clone(), msg["id"].clone());
            calls.all().insert(id.to_string(), None);
            std::thread::spawn(move || {
                let trek = |method: &str, params: &Value| match client.as_ref() {
                    Some(client) => calls.ask(&id, client, method, params),
                    None => Err(NO_TREK.to_string()),
                };
                // A call's answer doesn't say whose it is.
                let answer = handle(&name, None, &msg, &trek);
                // One the agent gave up gets none.
                let wanted = calls.all().remove(&id.to_string()).is_some();
                if let Some(answer) = answer.filter(|_| wanted) {
                    write(&out, &answer);
                }
            });
        } else if msg["method"] == "notifications/cancelled" {
            calls.give_up(&msg["params"]["requestId"]);
        } else if let Some(answer) = handle(&name, whose.as_deref(), &msg, &trek)
            && !write(&out, &answer)
        {
            break;
        }
    }
    eprintln!("trek-mcp: stdin closed, exiting");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agents_requests_go_to_trek_and_its_answers_come_back() {
        let seen = Mutex::new(vec![]);
        let trek = |method: &str, params: &Value| {
            seen.lock()
                .unwrap()
                .push((method.to_string(), params.clone()));
            match (method, params["name"].as_str()) {
                ("remote_tools", _) => Ok(
                    json!({ "tools": [{ "name": "search", "inputSchema": { "type": "object" } }] }),
                ),
                ("remote_call", Some("search")) => Ok(
                    json!({ "content": [{ "type": "text", "text": "3 results" }], "structuredContent": { "n": 3 } }),
                ),
                _ => Err(
                    "linear needs you to sign in again: Settings › Connections in Trek."
                        .to_string(),
                ),
            }
        };
        let ask = |msg: Value| handle("linear", None, &msg, &trek);
        let hello = ask(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } })).unwrap();
        assert_eq!(hello["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(hello["result"]["serverInfo"]["name"], "linear");
        assert_eq!(hello["result"].get("instructions"), None);
        assert_eq!(
            ask(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })),
            None
        );
        let list = ask(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
        assert_eq!(list["result"]["tools"][0]["name"], "search");
        // The server's whole answer, not only its text.
        let found = ask(json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/call", "params": { "name": "search", "arguments": { "q": "bug" } } })).unwrap();
        assert_eq!(found["id"], "a");
        assert_eq!(found["result"]["structuredContent"]["n"], 3);
        // What went wrong is the tool's answer, in words.
        let failed = ask(json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "other" } })).unwrap();
        assert_eq!(failed["result"]["isError"], true);
        assert!(
            failed["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("sign in again")
        );
        assert_eq!(
            *seen.lock().unwrap(),
            [
                ("remote_tools".to_string(), json!({ "server": "linear" })),
                (
                    "remote_call".to_string(),
                    json!({ "server": "linear", "name": "search", "arguments": { "q": "bug" } })
                ),
                (
                    "remote_call".to_string(),
                    json!({ "server": "linear", "name": "other", "arguments": {} })
                ),
            ]
        );
        assert_eq!(
            ask(json!({ "jsonrpc": "2.0", "id": 5, "method": "prompts/list" })).unwrap()["result"]
                ["prompts"],
            json!([])
        );
        assert_eq!(
            ask(json!({ "jsonrpc": "2.0", "id": 6, "method": "nope" })).unwrap()["error"]["code"],
            rpc::METHOD_NOT_FOUND
        );
        // A list that can't be had is an error the agent shows, not a server with no tools.
        let down = |_: &str, _: &Value| Err::<Value, _>("Couldn't reach it.".to_string());
        let list = handle(
            "linear",
            None,
            &json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/list" }),
            &down,
        )
        .unwrap();
        assert_eq!(list["error"]["message"], "Couldn't reach it.");
    }

    #[test]
    fn an_agent_is_told_whose_account_a_server_is() {
        let hello = handle(
            "gmail-2",
            Some("Gmail (maya@example.com)"),
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }),
            &|_, _| Ok(Value::Null),
        )
        .unwrap();
        // The name is what its tools are called by, and stays.
        assert_eq!(hello["result"]["serverInfo"]["name"], "gmail-2");
        let said = hello["result"]["instructions"].as_str().unwrap();
        assert!(said.contains("Gmail (maya@example.com)"), "{said}");
    }
}
