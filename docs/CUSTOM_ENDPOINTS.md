# Custom OpenAI-compatible endpoints

Trek's own agent loop (the threads that run on an API key or a local model, not on an agent's CLI) talks to eight hosted providers and to Ollama, LM Studio, llama.cpp and MLX. A **custom endpoint** adds anything else that speaks OpenAI's Chat Completions API: a company's gateway, LiteLLM, vLLM, a model server on another computer, a hosted router Trek doesn't list.

Its models show up in the composer's model menu under the name you gave it, and a thread on one gets the same tools and the same approval levels as a thread on any other API model.

## Add one

**Settings › Models**, under **Your own endpoint**, **Add endpoint…**:

| Field | What goes in it |
|---|---|
| Name | What the model menu calls it. Empty: the address's host. |
| Address | Where the API starts, usually ending in `/v1`. |
| Key | Optional. Many servers take none. |
| Models | Optional. Model ids, separated by commas, for a server that lists none or fewer than you use. |

Trek asks the server for its models (`GET <address>/models`) as soon as it's added, and says what it found beside the name: **Works · 12 models**, **Answers, but lists no models** (type the ids in the Models field), or one line about what's wrong. **Check** asks again. You can add as many endpoints as you like.

The row's **Edit** changes the name, the typed models and the key. A new address is a new endpoint: a key saved for one address is never sent to another, and Trek doesn't follow a redirect to somewhere else.

## Addresses

Typed the way you'd say them, and made whole:

| You type | Trek uses |
|---|---|
| `llm.example.com` | `https://llm.example.com/v1` |
| `192.168.1.20:11434` | `http://192.168.1.20:11434/v1` |
| `localhost:8000` | `http://localhost:8000/v1` |
| `https://llm.example.com/api/v1/chat/completions` | `https://llm.example.com/api/v1` |

`https://` works anywhere. Plain `http://` is for this computer and your own network only (`localhost`, `127.0.0.0/8`, `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, link-local addresses, Tailscale's `100.64.0.0/10`, IPv6 loopback, unique-local and link-local addresses, and names ending in `.local`, `.lan`, `.home.arpa`, `.internal`, `.ts.net` or with no dot at all). Anywhere else, `http://` is refused, because the conversation and the key would cross the internet readable by anyone on the way. An address can't carry a name and password (`https://user:pw@…`): the key has its own field. A query or fragment is dropped.

This is the check the iPhone app uses for "a server of your own" (Settings › This iPhone). The two lists are separate.

## The key

The key is kept where every provider's key is: the system's secret store (the Keychain on a Mac), under the endpoint's id and the place it answers (scheme, host and port), never in the settings file. It goes to that endpoint's address as a bearer token and to nowhere else: an address changed in the settings file to another host finds no key, and none is sent. **Remove key** and **Remove endpoint** also end the threads running on that endpoint, which hold a copy of the key. **Remove key** deletes it; **Remove endpoint** (after a confirmation) deletes it too, with the endpoint and its list of models. Trek reads the store again after deleting, and says if the key is still there.

## What works, and what happens when it doesn't

- **Streaming and tools.** Requests stream, with tools. A server that rejects tools gets none: the thread says "This model can't use tools, so it can only answer in words", and the model answers in words. A server that isn't set up for tools says what turns them on: for vLLM, start it with `--enable-auto-tool-choice` and `--tool-call-parser`; for llama.cpp, `--jinja`.
- **A server that doesn't stream**, or ignores `stream: true`, and answers with the finished reply in one piece: Trek reads that as the answer, tool calls included.
- **Not sent.** A reasoning setting and the usage option: a server that doesn't know a field may refuse it. Whatever usage the server reports anyway is counted. Prices of a custom endpoint's models aren't known, so no cost is estimated for them.
- **What isn't supported.** Only the Chat Completions wire: not the Responses API, and not Anthropic's Messages API (use Trek's Anthropic provider for that).

What goes wrong at an endpoint is said in one line, and the request isn't repeated:

| It says | When |
|---|---|
| *Name* wants a key. Add the one it was set up with in Settings → Models. | The server answered 401 or 403 and no key was sent. |
| *Name* refused this key. Check it in Settings → Models. | The server answered 401 with a key. |
| *Name* has no model called *model*. Pick one from its list in the model menu, or type its id in Settings → Models. | The server says the model doesn't exist. An error that is about something else (a tool setting, a full context) is shown as the server worded it, or handled, not as a missing model. |
| *Name* has no chat endpoint at *address*/chat/completions. Is the address the API's base URL? It usually ends in /v1. | The server answered 404 or 405. |
| *Name* answered, but not with a chat reply (it began with …). | A web page or something else came back where the API should be. |
| Nothing answers at *host:port*. Is the server running, and set to answer other computers and not just itself? | The connection was refused at an address on your own network. |
| *Name* sends this address to *new address*. An endpoint's address can't be changed: add a new endpoint at that address. | The server answered with a redirect. Trek never follows one. |

A thread that was on an endpoint you removed says so at its next message, and to pick another model.

## Privacy

What you send in a thread on a custom endpoint goes to the address you typed, under that server's own terms. Trek's usage totals (when you've said yes to them) count it as `direct:other` and its models as `other`: the endpoint's name, address and model ids are never sent. See [PRIVACY.md](PRIVACY.md).

## For contributors

- `crates/trek-core/src/custom_endpoint.rs`: addresses, the private-network rule, ids (`custom-` and eight hex digits), and the registry that makes each endpoint a `DirectProvider` for `catalog::direct_provider`.
- `Settings::custom_endpoints` (`crates/trek-core/src/settings.rs`): id, name, address, typed models.
- `crates/trek-agents/src/direct/custom.rs`: asking an endpoint for its models, its one-line errors, and reading a reply that wasn't streamed.
- `crates/trek-app/src/workspace/custom_endpoints.rs` and `crates/trek-app/src/settings_view/custom_endpoints.rs`: adding, checking and removing, and the Settings section.
- Tests: `custom_endpoint::tests`, `direct::custom::tests`, and the `a_custom_endpoint…` session tests in `direct.rs`.
