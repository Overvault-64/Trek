#!/usr/bin/env python3
"""A stand-in for the services the iPhone app signs in to or takes a plan's key for (Hugging Face,
Kilo, NanoGPT, Kimi Code, MiniMax, OpenCode Go, Ollama Cloud), with no account and nobody's usage.

    ios/scripts/providers-standin.py --dir "$(mktemp -d)"
    xcrun simctl keychain <udid> add-root-cert <dir>/ca.crt
    xcrun simctl launch <udid> dev.trek.TrekMobile -TrekProviderServer https://localhost:8444

Each service is at its id, then its own real path (`/kilo/token`). It checks what the services' docs
ask of the client and says what was wrong. A key is any text; one with "bad" in it is refused, and
one with "out" in it has used its plan up. A message with "limit" in it gets the limit too.
Every token is made up when it starts. Debug builds only: a release build ignores the argument.
"""
import argparse, base64, hashlib, http.server, json, os, secrets, ssl, subprocess, time
import urllib.parse as up

A = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
A.add_argument("--dir", required=True, help="where its certificates go (chatgpt-standin.py's will do)")
A.add_argument("--port", type=int, default=8444)
A.add_argument("--expires", type=int, default=600, help="seconds an access token lasts")
O = A.parse_args()
CLIENT = "https://trekdesktop.com/.well-known/oauth-cimd"
PEOPLE = {"huggingface": ["ada", "grace"], "kilo": ["ada@example.com", "grace@example.com"], "nanogpt": ["one", "two"]}
codes, tokens, refreshes = {}, {}, {}
at = lambda n: os.path.join(O.dir, n)
os.makedirs(O.dir, exist_ok=True)


def openssl(*a):
    subprocess.run(["openssl", *a], capture_output=True, check=True)


def certificates():
    if os.path.exists(at("s.crt")):
        return
    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-subj", "/CN=Trek stand-in CA", "-keyout", at("ca.key"), "-out", at("ca.crt"))
    openssl("req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=localhost", "-keyout", at("s.key"), "-out", at("s.csr"))
    with open(at("ext"), "w") as f:
        f.write("subjectAltName=DNS:localhost,IP:127.0.0.1\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n")
    openssl("x509", "-req", "-in", at("s.csr"), "-CA", at("ca.crt"), "-CAkey", at("ca.key"), "-CAcreateserial", "-days", "30", "-extfile", at("ext"), "-out", at("s.crt"))


iso = lambda secs: time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime(time.time() + secs))
s256 = lambda v: base64.urlsafe_b64encode(hashlib.sha256(v.encode()).digest()).rstrip(b"=").decode()


def models(p):
    chat = lambda i, n, **more: {"id": i, "name": n, "object": "model"} | more
    if p == "kilo":
        return [chat("anthropic/claude-opus-5.5", "Anthropic: Claude Opus 5.5", supported_parameters=["reasoning", "tools"], opencode={"reasoning_options": [{"type": "effort", "values": ["low", "medium", "high"]}]}),
                chat("openai/gpt-5.6-sol", "OpenAI: GPT-5.6 Sol", supported_parameters=["tools"]), chat("moonshotai/kimi-k3", "MoonshotAI: Kimi K3", supported_parameters=["tools"])]
    if p == "nanogpt":
        return [chat("claude-opus-5.5", "Claude Opus 5.5", reasoning={"supported_efforts": ["low", "medium", "high"]}), chat("deepseek-v4", "DeepSeek V4")]
    if p == "opencode-go":
        return [chat("glm-5", "GLM 5", type="chat", capabilities={"reasoning": {"effort": ["none", "low", "high"]}}), chat("kimi-k3", "Kimi K3", type="chat"), chat("embed", "Embed", type="embedding")]
    if p == "ollama-cloud":
        return [{"id": "gpt-oss:120b", "object": "model"}, {"id": "qwen3-coder:480b", "object": "model"}]
    if p == "minimax":
        return [{"id": "MiniMax-M4", "object": "model"}, {"id": "speech-3", "object": "model"}]
    if p == "huggingface":
        return [{"id": "zai-org/GLM-5", "object": "model"}, {"id": "moonshotai/Kimi-K3", "object": "model"}]
    return []


def usage(p, out):
    if p == "minimax":
        return {"base_resp": {"status_code": 0}, "model_remains": [{"current_interval_status": 2 if out else 1, "current_interval_used_percent": 100 if out else 38, "end_time": int((time.time() + 7800) * 1000),
                "current_weekly_status": 1, "current_weekly_used_percent": 61, "weekly_end_time": int((time.time() + 3 * 86400) * 1000)}]}
    if p == "opencode-go":
        return {"usage": {"rolling": {"percent": 100 if out else 24, "resetsAt": iso(5400), "status": "rate-limited" if out else "ok"}, "weekly": {"percent": 72, "resetsAt": iso(2 * 86400), "status": "ok"},
                          "monthly": {"percent": 41, "resetsAt": iso(12 * 86400), "status": "ok"}}}
    if p == "ollama-cloud":
        return {"included": {"balance_usd": 0 if out else 12.4, "allowance_usd": 20, "period": {"until": iso(9 * 86400)}}, "purchased": {"balance_usd": 0}}
    if p == "kilo":
        return {"account": {"id": "a", "email": "ada@example.com"}, "balance": {"credits": 0 if out else 18.25, "isDepleted": out}}
    return {"usd_spendable_balance": 0 if out else 7.5}


class Services(http.server.BaseHTTPRequestHandler):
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

    def wrong(self, what):
        print("  WRONG:", what, flush=True)
        self.say(400, {"error": "invalid_request", "error_description": f"stand-in: {what}"})

    def place(self):
        u = up.urlparse(self.path)
        p, _, rest = u.path.lstrip("/").partition("/")
        return p, "/" + rest, {k: v[0] for k, v in up.parse_qs(u.query).items()}

    def bearer(self):
        """The key sent, or None (answered) when it isn't good."""
        t = (self.headers.get("Authorization") or "").removeprefix("Bearer ")
        known = tokens.get(t)
        if not t or "bad" in t or (t.startswith("standin-") and (not known or known[1] < time.time())):
            self.say(401, {"error": {"message": "stand-in: unknown or expired token"}})
            return None
        if not (self.headers.get("User-Agent") or "").startswith("Trek/"):
            self.wrong("the User-Agent isn't Trek's own")
            return None
        return t

    def do_GET(self):
        p, path, q = self.place()
        if path in ("/authorize", "/oauth/authorize", "/auth"):
            return self.page(p, q)
        if path == "/oauth/userinfo":
            t = (self.headers.get("Authorization") or "").removeprefix("Bearer ")
            who = tokens.get(t, ("nobody", 0))[0]
            return self.say(200, {"sub": who, "preferred_username": who})
        t = self.bearer()
        if not t:
            return
        if path.endswith("/models"):
            return self.say(404, {"error": "none"}) if p == "kimi-code" else self.say(200, {"object": "list", "data": models(p)})
        if path == "/api/v1/profile":
            who = tokens.get(t, ("ada@example.com", 0))[0]
            return self.say(200, usage(p, "out" in t) | {"account": {"id": who, "email": who}})
        if path in ("/api/whoami-v2",):
            return self.say(200, {"name": "ada"})
        self.say(200, usage(p, "out" in t))

    def page(self, p, q):
        nano = p == "nanogpt"
        back = q.get("callback_url" if nano else "redirect_uri", "")
        r = up.urlparse(back)
        for ok, what in [(nano or q.get("client_id") == CLIENT, "client_id"), (r.scheme == "http" and r.hostname == "127.0.0.1" and r.port and r.path == "/callback", "the address to come back to"),
                         (q.get("code_challenge_method") == "S256" and q.get("code_challenge"), "PKCE"), (q.get("state"), "state"), (q.get("scope"), "scope"),
                         (p != "kilo" or q.get("resource") == "https://ai-gateway.kilo.ai", "resource")]:
            if not ok:
                return self.wrong(what)

        def go(who):
            code = "standin-code-" + secrets.token_hex(8)
            codes[code] = (p, who, q["code_challenge"], back)
            return back + "?" + up.urlencode({"code": code, "state": q["state"]} | ({"iss": "https://uts.kiloapps.io"} if p == "kilo" else {}))

        no = back + "?" + up.urlencode({"error": "access_denied", "state": q["state"]})
        links = "".join(f'<p><a href="{go(w)}">Allow as {w}</a>' for w in PEOPLE.get(p, ["ada"])) + f'<p><a href="{no}">Cancel</a>'
        self.say(200, f'<!doctype html><meta name=viewport content="width=device-width"><body style="font:20px system-ui;padding:24px"><h2>Stand-in sign-in</h2><p>Not {p}. Trek asks to use a made-up account.{links}', "text/html; charset=utf-8")

    def grant(self, p, who):
        make = lambda kind: f"standin-{kind}-" + secrets.token_hex(10)
        a, r = make("access"), make("refresh")
        tokens[a] = (who, time.time() + O.expires)
        refreshes[r] = (p, who)
        if p != "kilo":
            return {"access_token": a, "refresh_token": r, "expires_in": O.expires}
        b = make("profile")
        tokens[b] = tokens[a]
        return {"refresh_token": r, "issued_tokens": [{"scope": "kilo-gateway:inference", "access_token": a, "expires_in": O.expires}, {"scope": "kilo-gateway:profile.read", "access_token": b, "expires_in": O.expires}]}

    def do_POST(self):
        p, path, _ = self.place()
        raw = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        if path.endswith("/chat/completions"):
            return self.answer(p, json.loads(raw))
        if path.endswith("/check-balance"):
            t = self.bearer()
            return t and self.say(200, usage(p, "out" in t))
        if path.endswith("revoke"):
            f = {k: v[0] for k, v in up.parse_qs(raw.decode()).items()}
            refreshes.pop(f.get("token"), None)
            tokens.pop(f.get("token"), None)
            return self.say(200, "{}")
        f = json.loads(raw) if p == "nanogpt" else {k: v[0] for k, v in up.parse_qs(raw.decode()).items()}
        if "client_secret" in f:
            return self.wrong("a client secret")
        if f.get("grant_type") == "refresh_token":
            # Good once.
            was = refreshes.pop(f.get("refresh_token"), None)
            return self.say(200, self.grant(*was)) if was else self.say(400, {"error": "invalid_grant"})
        service, who, challenge, back = codes.pop(f.get("code"), (None, None, None, None))
        if service != p or (p != "nanogpt" and f.get("redirect_uri") != back):
            return self.say(400, {"error": "invalid_grant"})
        if s256(f.get("code_verifier", "")) != challenge:
            return self.wrong("code_verifier")
        if p == "nanogpt":
            key = "standin-key-" + secrets.token_hex(10)
            tokens[key] = (who, time.time() + 86400)
            return self.say(200, {"key": key, "client_id": "standin-client"})
        self.say(200, self.grant(p, who))

    def answer(self, p, o):
        t = self.bearer()
        if not t:
            return
        said = next((m["content"] if isinstance(m["content"], str) else " ".join(x.get("text", "") for x in m["content"]) for m in reversed(o["messages"]) if m["role"] == "user"), "")
        if p == "opencode-go" and not self.headers.get("x-opencode-session"):
            return self.wrong("x-opencode-session")
        if "out" in t or "limit" in said.lower():
            return self.say(429, {"error": {"message": "You've reached your 5-hour usage limit. Upgrade your plan or wait for the reset."}})
        words = f"This is the stand-in for {p}, speaking as {o['model']}. You said: “{said[:200]}”.".split()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True
        for e in [{"choices": [{"index": 0, "delta": {"content": w + " "}}]} for w in words] + [{"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 1400, "completion_tokens": 160}}]:
            self.wfile.write(f"data: {json.dumps(e)}\n\n".encode())
            self.wfile.flush()
            time.sleep(0.03)
        self.wfile.write(b"data: [DONE]\n\n")


if __name__ == "__main__":
    certificates()
    s = http.server.ThreadingHTTPServer(("127.0.0.1", O.port), Services)
    c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    c.load_cert_chain(at("s.crt"), at("s.key"))
    s.socket = c.wrap_socket(s.socket, server_side=True)
    print(f"The services' stand-in at https://localhost:{O.port}\nCA: {at('ca.crt')}", flush=True)
    s.serve_forever()
