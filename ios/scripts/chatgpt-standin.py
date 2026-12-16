#!/usr/bin/env python3
"""A stand-in for OpenAI's sign-in and API, and for a model server of the user's own, to drive the
iPhone app's ChatGPT and "Add your own server" screens with no account and nobody's usage.

    ios/scripts/chatgpt-standin.py --dir "$(mktemp -d)"
    xcrun simctl keychain <udid> add-root-cert <dir>/ca.crt
    xcrun simctl launch <udid> dev.trek.TrekMobile -TrekChatGPTServer https://localhost:8443

It checks what OpenAI's docs ask of the client (the first registration's fields, PKCE, the redirect,
the fields the Responses route refuses) and answers with an error saying which one was wrong. A
message with "limit" in it gets the plan's limit; "slow" streams slowly; "fail" fails part way.
A message with a link has it read the page with Trek's web_fetch when the turn was given that tool; when it
wasn't, it says it can't open links, and complains here if the app didn't tell it so.
http://localhost:11534/v1 is a plain Chat Completions server (key optional, `--key` requires one).
Every token is made up when it starts. Debug builds only: a release build ignores the argument.
"""
import argparse, base64, hashlib, http.server, json, os, re, secrets, ssl, subprocess, threading, time
import urllib.parse as up

A = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
A.add_argument("--dir", required=True, help="where its keys and certificates go")
A.add_argument("--port", type=int, default=8443)
A.add_argument("--plain-port", type=int, default=11534)
A.add_argument("--plain-host", default="127.0.0.1", help="where the plain server listens: this Mac's LAN or Tailscale address to reach it from an iPhone")
A.add_argument("--key", default="", help="the key the plain server wants")
A.add_argument("--expires", type=int, default=3600, help="seconds an access token lasts")
A.add_argument("--no-plan", action="store_true", help="the first sign-in leaves plan use off")
O = A.parse_args()
ISSUER = f"https://localhost:{O.port}"
RESOURCE = "https://api.openai.com/v1"
PLAN = "chatgpt.tokens.use.direct"
MODELS = [("gpt-6-standin", "GPT-6", "list"), ("gpt-6-mini-standin", "GPT-6 mini", "list"), ("hidden", "Hidden", "hide")]
codes, refreshes, access, clients = {}, {}, {}, {}
os.makedirs(O.dir, exist_ok=True)
at = lambda n: os.path.join(O.dir, n)


def openssl(*a, data=None):
    return subprocess.run(["openssl", *a], input=data, capture_output=True, check=True).stdout


def certificates():
    if not os.path.exists(at("ca.crt")):
        openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-subj", "/CN=Trek stand-in CA", "-keyout", at("ca.key"), "-out", at("ca.crt"))
        openssl("req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=localhost", "-keyout", at("s.key"), "-out", at("s.csr"))
        with open(at("ext"), "w") as f:
            f.write("subjectAltName=DNS:localhost,IP:127.0.0.1\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n")
        openssl("x509", "-req", "-in", at("s.csr"), "-CA", at("ca.crt"), "-CAkey", at("ca.key"), "-CAcreateserial", "-days", "30", "-extfile", at("ext"), "-out", at("s.crt"))
    if not os.path.exists(at("sign.key")):
        openssl("genrsa", "-out", at("sign.key"), "2048")


b64 = lambda b: base64.urlsafe_b64encode(b).rstrip(b"=").decode()


def jwks():
    n = openssl("rsa", "-in", at("sign.key"), "-noout", "-modulus").decode().split("=")[1].strip()
    return {"keys": [{"kty": "RSA", "kid": "standin", "alg": "RS256", "use": "sig", "e": "AQAB", "n": b64(bytes.fromhex(n))}]}


def id_token(client, nonce, who):
    now = int(time.time())
    head = b64(json.dumps({"alg": "RS256", "kid": "standin", "typ": "JWT"}).encode())
    body = b64(json.dumps({"iss": ISSUER, "aud": client, "sub": who["sub"], "email": who["email"], "name": who["name"], "nonce": nonce, "iat": now, "exp": now + 3600}).encode())
    return f"{head}.{body}." + b64(openssl("dgst", "-sha256", "-sign", at("sign.key"), data=f"{head}.{body}".encode()))


def grant(client, scopes):
    a, r = "standin-access-" + secrets.token_hex(12), "standin-refresh-" + secrets.token_hex(12)
    access[a] = (client, time.time() + O.expires, scopes)
    refreshes[r] = (client, scopes)
    return {"access_token": a, "refresh_token": r, "token_type": "Bearer", "expires_in": O.expires, "scope": " ".join(scopes)}


class Base(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, f, *a):
        # The path alone: a query carries codes.
        print(time.strftime("%H:%M:%S"), self.command, self.path.split("?")[0], *a[1:2], flush=True)

    def say(self, status, o, kind="application/json"):
        b = o.encode() if isinstance(o, str) else json.dumps(o).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def body(self):
        return self.rfile.read(int(self.headers.get("Content-Length") or 0))

    def stream(self, events, slow=False):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True
        for e in events:
            self.wfile.write(f"data: {e if isinstance(e, str) else json.dumps(e)}\n\n".encode())
            self.wfile.flush()
            time.sleep(0.6 if slow else 0.03)


class OpenAI(Base):
    def wrong(self, what):
        print("  WRONG:", what, flush=True)
        self.say(400, {"error": {"code": "invalid_request", "message": f"stand-in: {what}"}})

    def do_GET(self):
        u = up.urlparse(self.path)
        q = {k: v[0] for k, v in up.parse_qs(u.query).items()}
        if u.path == "/.well-known/jwks.json":
            return self.say(200, jwks())
        if u.path == "/v1/models":
            if not self.who():
                return
            return self.say(200, {"models": [{"slug": s, "display_name": n, "visibility": v, "supported_reasoning_levels": [{"effort": e} for e in ("low", "medium", "high")]} for s, n, v in MODELS]})
        if u.path != "/api/accounts/authorize":
            return self.say(404, {"error": "not_found"})
        first = q.get("client_id") == "dynamic_agent_client"
        r = up.urlparse(q.get("redirect_uri", ""))
        checks = [
            (first or q.get("client_id") in clients, "client_id is neither dynamic_agent_client nor one it issued"),
            (not first or q.get("agent_name_hint") == "Trek", "agent_name_hint on a first registration"),
            (q.get("ext_agent_host_id", "").startswith("urn:uuid:"), "ext_agent_host_id"),
            (r.scheme == "http" and r.hostname == "127.0.0.1" and r.port and r.path == "/auth/callback", "redirect_uri"),
            (q.get("response_type") == "code", "response_type"), (q.get("resource") == RESOURCE, "resource"),
            (q.get("code_challenge_method") == "S256" and q.get("code_challenge"), "PKCE"), (q.get("state") and q.get("nonce"), "state and nonce"),
            ({"openid", "offline_access", "resource.invoke", PLAN} <= set(q.get("scope", "").split()), "scope"),
        ]
        for ok, what in checks:
            if not ok:
                return self.wrong(what)

        def back(email, plan):
            client = q["client_id"] if not first else "oaiapp_standin_" + hashlib.sha256((email + q["ext_agent_host_id"]).encode()).hexdigest()[:10]
            code = "standin-code-" + secrets.token_hex(8)
            who = {"sub": "user-" + hashlib.sha256(email.encode()).hexdigest()[:12], "email": email, "name": email.split("@")[0].title()}
            clients[client] = who
            scopes = [s for s in q["scope"].split() if s != PLAN or plan]
            codes[code] = (client, q, who, scopes)
            return q["redirect_uri"] + "?" + up.urlencode({"code": code, "state": q["state"], "client_id": client})

        plan = not O.no_plan or q.get("prompt") == "consent"
        known = clients.get(q["client_id"])
        people = [known["email"]] if known else ["ada@example.com", "grace@example.com"]
        no = q["redirect_uri"] + "?" + up.urlencode({"error": "access_denied", "state": q["state"]})
        links = "".join(f'<p><a href="{back(e, plan)}">Allow as {e}</a>' for e in people) + f'<p><a href="{no}">Cancel</a>'
        self.say(200, f'<!doctype html><meta name=viewport content="width=device-width"><body style="font:20px system-ui;padding:24px"><h2>Stand-in sign-in</h2><p>Not OpenAI. Trek asks to use a made-up plan.{links}', "text/html; charset=utf-8")

    def who(self):
        t = (self.headers.get("Authorization") or "").removeprefix("Bearer ")
        client, until, scopes = access.get(t, (None, 0, []))
        if not client or until < time.time():
            self.say(401, {"error": {"code": "invalid_token", "message": "stand-in: expired or unknown token"}})
            return None
        if PLAN not in scopes:
            self.say(403, {"error": {"code": "chatpass_v2_scope_not_authorized", "message": "stand-in: no plan scope"}})
            return None
        return client

    def do_POST(self):
        raw = self.body()
        if self.path == "/v1/responses":
            return self.respond(raw)
        f = {k: v[0] for k, v in up.parse_qs(raw.decode()).items()}
        if "client_secret" in f:
            return self.wrong("a client secret")
        if self.path == "/api/accounts/oauth/revoke":
            refreshes.pop(f.get("token"), None)
            return self.say(200, "")
        if self.path != "/api/accounts/oauth/token":
            return self.say(404, {"error": "not_found"})
        if f.get("resource") != RESOURCE:
            return self.wrong("resource at the token endpoint")
        if f.get("grant_type") == "refresh_token":
            # Good once.
            client, scopes = refreshes.pop(f.get("refresh_token"), (None, []))
            if not client or client != f.get("client_id"):
                return self.say(400, {"error": "invalid_grant"})
            return self.say(200, grant(client, scopes))
        client, q, who, scopes = codes.pop(f.get("code"), (None, {}, {}, []))
        if not client or client != f.get("client_id") or f.get("redirect_uri") != q["redirect_uri"]:
            return self.say(400, {"error": "invalid_grant"})
        if b64(hashlib.sha256(f.get("code_verifier", "").encode()).digest()) != q["code_challenge"]:
            return self.wrong("code_verifier")
        self.say(200, grant(client, scopes) | {"id_token": id_token(client, q["nonce"], who)})

    def respond(self, raw):
        if not self.who():
            return
        o = json.loads(raw)
        if o.get("store") is not False or o.get("stream") is not True:
            return self.wrong("store must be false and stream true")
        refused = {"previous_response_id", "conversation", "background", "max_output_tokens", "temperature", "top_p", "truncation", "user", "metadata", "prompt", "service_tier"} & set(o)
        if refused:
            return self.wrong(f"fields the route refuses: {sorted(refused)}")
        if any(t.get("type") != "namespace" for t in o.get("tools", [])):
            return self.wrong("tools outside a namespace")
        if any(i.get("role") in ("system", "developer") for i in o["input"]):
            return self.wrong("a system message in input")
        said = next((p.get("text", "") for i in reversed(o["input"]) if i.get("role") == "user" for p in i["content"] if p.get("type") == "input_text"), "")
        if "limit" in said.lower():
            return self.say(429, {"error": {"code": "subscription_sharing_usage_limit_exceeded", "message": "limit"}})
        link = re.search(r"https?://\S+", said)
        tools = [t["name"] for n in o.get("tools", []) for t in n["tools"]]
        page = o["input"][-1].get("output") if o["input"][-1].get("type") == "function_call_output" else None
        print("  tools:", tools or "none", flush=True)
        if link and "web_fetch" in tools and page is None:
            call = {"type": "function_call", "id": "fc", "call_id": "call_" + secrets.token_hex(6), "namespace": "trek", "name": "web_fetch", "arguments": json.dumps({"url": link[0]})}
            return self.stream([{"type": "response.created", "response": {"id": "r"}}, {"type": "response.output_item.done", "output_index": 0, "item": call},
                                {"type": "response.completed", "response": {"output": [call], "usage": {"input_tokens": 120, "output_tokens": 12}}}])
        if link and not tools and "can't open links" not in o.get("instructions", ""):
            return self.wrong("a link, no tool to read it, and the instructions don't say so")
        answer = f"This is the stand-in speaking as {o['model']}. You said: “{said[:200]}”. There are {len(o['input'])} items in this conversation."
        if page is not None:
            words = " ".join(page.split())
            answer = f"I read the page. It begins: “{words[:160].rsplit(' ', 1)[0]}…”"
        elif link:
            answer = "I can't open links in this thread, so I can't tell you what that page says. Paste the text you want to talk about and I'll work from it."
        events = [{"type": "response.created", "response": {"id": "r"}}, {"type": "response.reasoning_summary_text.delta", "delta": "Reading the message."}]
        events += [{"type": "response.output_text.delta", "delta": w + " "} for w in answer.split()]
        if "fail" in said.lower():
            events = events[:8] + [{"type": "response.failed", "response": {"error": {"code": "server_error", "message": "stand-in: told to fail"}}}]
            return self.stream(events)
        items = [{"type": "reasoning", "id": "rs", "summary": [], "encrypted_content": "sealed"},
                 {"type": "message", "id": "m", "role": "assistant", "status": "completed", "content": [{"type": "output_text", "text": answer, "annotations": []}]}]
        events += [{"type": "response.output_item.done", "output_index": i, "item": x} for i, x in enumerate(items)]
        events.append({"type": "response.completed", "response": {"output": items, "usage": {"input_tokens": 120, "output_tokens": 40}}})
        self.stream(events, slow="slow" in said.lower())


class Plain(Base):
    def allowed(self):
        if not O.key or self.headers.get("Authorization") == f"Bearer {O.key}":
            return True
        self.say(401, {"error": {"message": "wrong key"}})

    def do_GET(self):
        if self.path == "/v1/models":
            return self.allowed() and self.say(200, {"object": "list", "data": [{"id": "qwen3:8b", "object": "model"}, {"id": "gemma4:12b", "object": "model"}]})
        self.say(404, "404 page not found", "text/plain")

    def do_POST(self):
        o = json.loads(self.body())
        if not self.allowed():
            return
        if o["model"] not in ("qwen3:8b", "gemma4:12b"):
            return self.say(404, {"error": {"message": f"model '{o['model']}' not found"}})
        words = f"This is your own server's {o['model']} speaking. The conversation stays on your network.".split()
        self.stream([{"choices": [{"index": 0, "delta": {"content": w + " "}}]} for w in words] + [{"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 20, "completion_tokens": 15}}, "[DONE]"])


if __name__ == "__main__":
    certificates()
    s = http.server.ThreadingHTTPServer(("127.0.0.1", O.port), OpenAI)
    c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    c.load_cert_chain(at("s.crt"), at("s.key"))
    s.socket = c.wrap_socket(s.socket, server_side=True)
    threading.Thread(target=http.server.ThreadingHTTPServer((O.plain_host, O.plain_port), Plain).serve_forever, daemon=True).start()
    print(f"OpenAI's stand-in at {ISSUER}, a server of your own at http://{O.plain_host}:{O.plain_port}/v1\nCA: {at('ca.crt')}", flush=True)
    s.serve_forever()
