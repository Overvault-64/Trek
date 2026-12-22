#!/usr/bin/env python3
"""Muse using Trek, the whole way (docs/muse.md): Trek's Worker in `wrangler dev` on this computer,
isolated Trek connected to it, and an MCP client in Muse's place. On a Mac, Deploy is pressed too:
the real wrangler, in Trek's terminal, against a stand-in for Cloudflare. Nothing is deployed
anywhere, and nothing goes to muse.ai. Run from the checkout after `trek-dev start`, with wrangler where `npx` finds it:

    python3 crates/trek-app/src/panels/browser/fixtures/muse_control.py [--shots <folder>]

With `--through <https address>`, Trek and Muse's side both go by that address to the same Worker:
a tunnel to port 47641 of this computer, for the way a deployed one is reached.

Ends "Muse using Trek: all N checks passed." or what failed (exit 1).

With --hold it stops once Muse is connected and may start work in a project, and is Muse for as long
as it's told to, to look at by hand (on a phone paired with `control pair-device`). A line on stdin:
`start <words>` asks for a thread, `access <level>` and `message <words>` are for that one, and `end`,
or no more lines, ends it. Each note Trek sends the
phone is printed, to give a simulator as a push.
"""

import json
import os
import re
import secrets
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SHOTS = sys.argv[sys.argv.index("--shots") + 1] if "--shots" in sys.argv else None
HOLD = "--hold" in sys.argv
THROUGH = sys.argv[sys.argv.index("--through") + 1].rstrip("/") if "--through" in sys.argv else None
sys.argv = sys.argv[:1]
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from muse_check import SITE, check, control, count, dev, results, serve, wait_for  # noqa: E402

PORT = 47641
WORKER = THROUGH or f"http://127.0.0.1:{PORT}"
WORK = tempfile.mkdtemp(prefix="trek-muse-control-")
HEARD = []  # what Muse was told, word for word
PROMPT = "mock:say Looked at the login test.\n\nThen fix it & keep <b>the rest</b> as it is."


def post(body, key, headers=()):
    """One POST to /mcp: its status and its JSON."""
    request = urllib.request.Request(f"{WORKER}/mcp", json.dumps(body).encode(), method="POST")
    request.add_header("Content-Type", "application/json")
    request.add_header("Accept", "application/json, text/event-stream")
    request.add_header("MCP-Protocol-Version", "2025-11-25")
    request.add_header("User-Agent", "muse-check")
    if key:
        request.add_header("Authorization", f"Bearer {key}")
    for k, v in headers:
        request.add_header(k, v)
    try:
        with urllib.request.urlopen(request, timeout=60) as r:
            text = r.read()
            return r.status, json.loads(text) if text else None
    except urllib.error.HTTPError as e:
        return e.code, None


def call(tool, args=None, key=None):
    """A tool's answer: (its text, and whether it's an error)."""
    body = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args or {}}}
    status, r = post(body, key or KEY[0])
    if status != 200:
        return status, True
    said = r["result"]["content"][0]["text"], r["result"]["isError"]
    HEARD.append(f"{tool}:\n{said[0]}")
    return said


def ids(said):
    """The threads an answer names: what's in brackets after each."""
    return re.findall(r"\[id ([\w-]+)\]", str(said))


class Later(threading.Thread):
    """A call that waits for the person."""

    def __init__(self, *args):
        super().__init__(daemon=True)
        self.args, self.said = args, None
        self.start()

    def run(self):
        self.said = call(*self.args)

    def answer(self):
        self.join(60)
        return self.said


def shot(name):
    if SHOTS:
        time.sleep(1)
        dev("screenshot", name, "--real", "--output", os.path.join(SHOTS, f"{name}.png"))


def narrow(name):
    """A shot of the same in the narrowest window, and back."""
    control("resize", "720", "900")
    shot(name)
    control("resize", "1280", "900")


def quiet():
    """Wait for the toast over the composer to go."""
    if SHOTS:
        time.sleep(8)


def locked(data):
    """Trek opened again with its keys saved by another build, as after an update."""
    with open(os.path.join(data, "bots", "bots.json"), encoding="utf-8") as f:
        bot = next(b["id"] for b in json.load(f)["bots"] if b.get("control"))
    os.environ["TREK_TEST_LOCKED_KEYS"] = f"bot-muse:{bot}"
    dev("start", "--no-build")
    control("resize", "1280", "900")
    settings()
    check("its keys locked: it asks to read them", wait_for(lambda: count("muse-unlock", "1"), 10))
    shot("13-locked")
    dev("stop")
    del os.environ["TREK_TEST_LOCKED_KEYS"]


class Cloudflare(BaseHTTPRequestHandler):
    """As much of Cloudflare's API as `wrangler deploy` asks for, for a person with two accounts."""

    port, refuses, deployed, asked, reached = 47642, False, [], threading.Event(), []

    def log_message(self, *_):
        pass

    def answer(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        path, status, result = self.path.split("?")[0], 200, {}
        accounts = [{"id": "a1", "name": "Acorn"}, {"id": "a2", "name": "Birch"}]
        if path == "/accounts":
            result = accounts
        elif path == "/memberships":
            result = [{"id": a["id"], "account": a} for a in accounts]
            Cloudflare.asked.set()
        elif path.endswith("/workers/subdomain"):
            result = {"subdomain": "birch" if "/a2/" in path else "acorn"}
        elif path.endswith("/workers/services/trek-muse"):
            status = 404
        elif path.endswith(("/workers/scripts", "/secrets")):
            result = []
        elif path.endswith("/deployments"):
            result = {"deployments": []}
        elif path.endswith("/workers/workers/trek-muse"):
            result = {"id": "t1", "name": "trek-muse", "subdomain": {"enabled": True, "previews_enabled": False}}
        elif path.endswith("/scripts/trek-muse") and self.command == "PUT":
            if Cloudflare.refuses:
                status = 400
            else:
                Cloudflare.deployed.append((path.split("/")[2], body.decode("utf-8", "replace")))
                result = {"id": "trek-muse", "tag": "t1", "etag": "e1", "startup_time_ms": 3, "deployment_id": "d1"}
        errors = [] if status == 200 else [{"code": 10090 if status == 404 else 10021, "message": "Not today"}]
        self.say(status, {"success": not errors, "errors": errors, "messages": [], "result": None if errors else result})

    do_GET = do_POST = do_PUT = answer

    def do_CONNECT(self):
        """Trek's way out, as its proxy: where it would have gone, and no further."""
        Cloudflare.reached.append(self.path)
        self.send_error(502)

    def say(self, status, value):
        text = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(text)))
        self.end_headers()
        self.wfile.write(text)


class Notes(BaseHTTPRequestHandler):
    """A stand-in for ntfy: what Trek would tell the person's phone."""

    port, heard = 47643, []

    def log_message(self, *_):
        pass

    def do_POST(self):
        note = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)))
        Notes.heard.append(note)
        if HOLD:
            print("note", json.dumps(note, ensure_ascii=False), flush=True)
        self.send_response(200)
        self.end_headers()


def a_shell():
    """The shell Trek's terminal runs its command in: no profile, a home of its own, and the
    stand-in in place of Cloudflare, signed in to already, so no browser opens."""
    home, shell = os.path.join(WORK, "home"), os.path.join(WORK, "sh")
    os.makedirs(home)
    here = f"http://127.0.0.1:{Cloudflare.port}"
    env = {
        "HOME": home, "npm_config_cache": os.path.expanduser("~/.npm"), "WRANGLER_SEND_METRICS": "false",
        "CLOUDFLARE_API_BASE_URL": here, "CLOUDFLARE_API_TOKEN": "stand-in",
        "WRANGLER_AUTH_URL": f"{here}/oauth2/auth", "WRANGLER_TOKEN_URL": f"{here}/oauth2/token",
    }
    with open(shell, "w", encoding="utf-8") as f:
        # As a person runs it: wrangler says other things to an agent.
        agents = [k for k in os.environ if re.match("CLAUDE|CODEX|AI_AGENT|AGENT|https_proxy$", k, re.I)]
        f.write(f"#!/bin/sh\nunset CLOUDFLARE_ACCOUNT_ID {' '.join(agents)}\n")
        f.writelines(f"export {k}={shlex.quote(v)}\n" for k, v in env.items())
        # Trek runs `$SHELL -l -c <command>`: without the `-l`, it reads no profile.
        f.write('[ "$1" = -l ] && shift\nexec /bin/sh "$@"\n')
    os.chmod(shell, 0o755)
    return shell


def deploys(data):
    """Deploy pressed in the settings of a Muse just added: the person picks an account there, checks
    the address it found and turns it on."""
    bots = os.path.join(data, "bots", "bots.json")
    with open(bots, encoding="utf-8") as f:
        kept = json.load(f)
    kept["bots"] = [b for b in kept["bots"] if not b.get("control")]
    with open(bots, "w", encoding="utf-8") as f:
        json.dump(kept, f)
    server = ThreadingHTTPServer(("127.0.0.1", Cloudflare.port), Cloudflare)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    # The address it finds is like a real one: Trek goes there by way of the stand-in, so no further.
    os.environ["HTTPS_PROXY"] = f"http://127.0.0.1:{Cloudflare.port}"
    os.environ.update(TREK_VERIFY_COMMAND="1", SHELL=a_shell())
    try:
        dev("start", "--no-build")
        control("resize", "1280", "900")
        settings()
        said = os.path.join(data, "bots", "muse-worker", "deployed.ndjson")
        ended = lambda: count("muse-deploy", "1")  # noqa: E731
        press("muse-deploy")
        check("Deploy runs in a terminal in the settings", count("muse-terminal", "1") and count("muse-deploy-stop", "1"))
        check("wrangler runs there", Cloudflare.asked.wait(180))
        time.sleep(5)
        shot("16-deploy-asks")
        control("key", "down")
        control("key", "enter")
        check("its question is answered there, and it's done", wait_for(ended, 60))
        with open(said, encoding="utf-8") as f:
            check("it says where the Worker is", "https://trek-muse.birch.workers.dev" in f.read())
        where, worker = Cloudflare.deployed[-1]
        owner = worker.split('"OWNER"')[1][:120] if '"OWNER"' in worker else ""
        check("in the account picked, with the hash of Trek's key", where == "a2" and re.search("[0-9a-f]{64}", owner))
        check("and nothing is on yet", count("muse-state", "0") and count("muse-deploy-error", "0"))
        shot("17-deployed")
        if SHOTS:
            narrow("19-deployed-narrow")
        Cloudflare.refuses = True
        press("muse-deploy")
        check("one that's refused says so", wait_for(lambda: count("muse-deploy-error", "1"), 60))
        shot("18-not-deployed")
        press("muse-on")
        with open(bots, encoding="utf-8") as f:
            on = next(b["control"] for b in json.load(f)["bots"] if b.get("control"))
        check("turned on, it's at the address Deploy found", on["on"] and on["worker"] == "https://trek-muse.birch.workers.dev", on)
        check("and that's where Trek connects", wait_for(lambda: "trek-muse.birch.workers.dev:443" in Cloudflare.reached, 20), Cloudflare.reached)
        dev("stop")
    finally:
        server.shutdown()


def new_key():
    path = os.path.join(WORK, "key")
    control("bots", "muse-key", path)
    with open(path, encoding="utf-8") as f:
        return f.read()


def settings():
    """Muse's settings, on screen."""
    dev("open", "bots")
    control("bots", "muse", SITE + "/")
    if not count("bot-settings", "1"):
        control("click", "bot-settings-open")


def press(element):
    control("reveal-in", "bot-settings", element)
    control("click", element)


def wrangler(folder):
    env = dict(os.environ, WRANGLER_SEND_METRICS="false", CI="1")
    log = open(os.path.join(WORK, "wrangler.log"), "w", encoding="utf-8")
    return subprocess.Popen(
        ["npx", "--no-install", "wrangler", "dev", "--config", os.path.join(folder, "wrangler.jsonc"),
         "--ip", "127.0.0.1", "--port", str(PORT), "--persist-to", os.path.join(WORK, "state")],
        cwd=WORK, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT, start_new_session=True,
    )


def up():
    try:
        return post({}, None)[0] == 401
    except OSError:
        return False


KEY = [None]


def main():
    status = json.loads(dev("status"))
    pid, data = status["pid"], status["data_dir"]
    if SHOTS:
        os.makedirs(SHOTS, exist_ok=True)
    pages = serve()
    notes = ThreadingHTTPServer(("127.0.0.1", Notes.port), Notes)
    threading.Thread(target=notes.serve_forever, daemon=True).start()
    control("push-to", str(Notes.port))
    project = os.path.join(WORK, "acorn")
    os.makedirs(project)
    subprocess.run(["git", "init", "-q", project], check=True)
    dev("project", project)
    control("resize", "1280", "900")
    settings()
    check("it's off at first", count("muse-on", "1") and count("muse-state", "0"))
    press("muse-on")
    check("no address: it says what one looks like", count("muse-error", "1"))
    shot("01-set-up")
    press("muse-worker")
    control("type", WORKER)
    press("muse-on")
    check("turned on, it says it can't reach the Worker", count("muse-state", "1"))
    shot("02-cant-reach")

    folder = os.path.join(data, "bots", "muse-worker")
    worker = wrangler(folder)
    try:
        check("the folder Trek wrote runs in wrangler", wait_for(up, 60))
        KEY[0] = new_key()
        with open(os.path.join(folder, "wrangler.jsonc"), encoding="utf-8") as f:
            check("with no key in it", KEY[0] not in f.read())
        check("Trek connects by itself", wait_for(lambda: call("list_projects")[1] is False, 90))
        settings()
        shot("03-connected")
        if HOLD:
            return hold()
        run(pid, pages, data)
    finally:
        try:
            os.killpg(worker.pid, signal.SIGTERM)
        except (ProcessLookupError, PermissionError):
            pass  # It ended by itself: macOS refuses to signal a group with nobody left in it.
        worker.wait(20)
    if sys.platform == "darwin":
        deploys(data)
    with open(os.path.join(WORK, "wrangler.log"), encoding="utf-8") as f:
        log = f.read()
    check("the Worker logged no key and no words", KEY[0] not in log and "login test" not in log)


def shared():
    """The name of the one project shared, once it is."""
    said = wait_for(lambda: re.search(r"shares 1 project with Muse: (.+)\.$", call("list_projects")[0]), 5)
    return said and said[1]


def hold():
    """Muse, let into the project and to start work, asking for what stdin says."""
    press("muse-project#0")
    control("click", "muse-mode-pick#1")
    project = shared()
    print("Muse is connected. start <words>, access <level>, message <words>, or end", flush=True)
    thread = ""
    for n, line in enumerate(sys.stdin):
        what, _, words = line.strip().partition(" ")
        if what == "end":
            return
        tool, args = {
            "access": ("change_access", {"thread_id": thread, "access": words}),
            "message": ("send_message", {"thread_id": thread, "message": words}),
        }.get(what, ("start_thread", {"project": project, "prompt": words}))
        said = call(tool, dict(args, request_id=f"hold-request-{os.getpid()}-{n}"))
        if tool == "start_thread":
            thread = (ids(said[0]) or [thread])[0]
        print(said, flush=True)


def asked(tool, **args):
    """What's put to the person, left there till the call gives up on them: the thread its card is
    on, which is open then, by the link Muse is given."""
    args["request_id"] = f"check-{tool}-{len(HEARD)}"
    said, error = call(tool, args)
    link = re.search(r"trek://thread/([\w-]+)", str(said))
    check(f"{tool}: Muse hears where the yes is", not error and link, said)
    dev("open", "thread:" + link[1])
    quiet()
    return link[1]


def came(words):
    """What Muse hears later of what it asked for last."""
    said = lambda: (lambda t: t if words in t else None)(call("look_at", {"what": "requests"})[0])  # noqa: E731
    return wait_for(said, 15)


def at_once(tool, **args):
    args["request_id"] = f"check-{tool}-{len(HEARD)}"
    said, error = call(tool, args)
    check(f"{tool}: at once", not error and "trek://" not in said, said)
    return said


def runs_trek(project, thread):
    """Muse running Trek: what can be undone done at once, and undone; the rest on a card."""
    settings()
    control("reveal-in", "bot-settings", "muse-mode")
    control("click", "muse-mode-pick#2")
    control("reveal-in", "bot-settings", "muse-mode")
    shot("21-runs-trek")
    look = lambda what, **more: call("look_at", dict(more, what=what))[0]  # noqa: E731
    was = re.search("theme: (\\w+)", look("settings"))[1]
    at_once("change_settings", setting="theme", to="paper")
    check("the theme is changed", "theme: paper" in look("settings"))
    control("reveal-in", "bot-settings", "bot-activity")
    undo = next((f"activity-undo#{n}" for n in range(6) if count(f"activity-undo#{n}", "1")), None)
    check("and has an Undo", undo)
    shot("22-undo")
    control("click", undo)
    check("which puts it back", wait_for(lambda: f"theme: {was}" in look("settings"), 5), look("settings"))
    at_once("change_thread", thread_id=thread, change="rename", to="Look over the tests")
    check("a thread is renamed", "“Look over the tests”" in call("list_threads")[0])

    # Looking round, as Muse would to tell the person what's going on.
    said = call("read_thread", {"thread_id": thread, "show": "transcript"})[0]
    check("a transcript has its steps", "The agent:" in said and "Muse:" in said, said)
    check("a search finds it", thread in ids(call("search", {"text": "signup"})[0]))
    new = call("whats_new")[0]
    since = re.search(r"since[^0-9]*([0-9]+-[0-9a-f]+)", new)
    check("what's new ends with where to go on from", since, new)
    said, error = call("whats_new", {"since": since[1]}) if since else ("", True)
    check("and then has nothing new", not error and thread not in ids(said), said)
    for what in ("usage", "recap", "bots", "models", "connections", "computers"):
        said, error = call("look_at", {"what": what})
        check(f"look_at {what}", not error and said, said)
    said = look("catalog", find="kaggle")
    check("the catalogue says what a connection needs", "a key: give a reference" in said, said)

    # More than asking first: a card, then an hour of messages.
    asked("change_access", thread_id=thread, access="auto")
    shot("23-access-card")
    control("click", "allow")
    check("access changes with a yes", came("“Auto”: done"), look("requests"))
    asked("send_message", thread_id=thread, message="mock:say The signup test passes too.")
    check("a message there can be allowed for an hour", count("allow-session", "1"))
    shot("24-hour-card")
    control("click", "allow-session")
    check("which the thread says", wait_for(lambda: count("muse-hour", "1"), 10))
    wait_for(lambda: " finished " in call("read_thread", {"thread_id": thread})[0], 20)
    at_once("send_message", thread_id=thread, message="mock:say And the logout test.")
    quiet()
    shot("25-hour")
    control("click", "muse-hour-end")
    check("and is ended there", wait_for(lambda: count("muse-hour", "0"), 5))

    # A start with more: one card that says all of it.
    asked("start_thread", project=project, prompt=PROMPT, access="auto", model="mock-deep", effort="high")
    shot("26-start-with-more")
    control("click", "deny")

    # A connection by a reference to its key, and never by the key.
    said, error = call("connect", {
        "action": "add", "connection": "Kaggle", "request_id": "check-connect-key",
        "values": [{"name": "API token", "value": "not-a-reference"}],
    })
    check("a key itself is refused", error and "Send the reference" in said and "not-a-reference" not in said, said)
    asked("connect", action="add", connection="Kaggle", values=[{"name": "API token", "value": "keychain://KAGGLE"}])
    shot("27-connection-card")
    control("click", "deny")
    check("and a no is told later", came("the answer in Trek was no"), look("requests"))
    # Two noes by now: a yes to the next, so it may go on asking.

    # Git.
    folder = os.path.join(WORK, "acorn")
    for k, v in (("user.name", "Check"), ("user.email", "check@example.com"), ("commit.gpgsign", "false")):
        subprocess.run(["git", "-C", folder, "config", k, v], check=True)
    with open(os.path.join(folder, "README.md"), "w", encoding="utf-8") as f:
        f.write("# Acorn\n")
    said = call("read_thread", {"thread_id": thread, "show": "changes"})[0]
    check("the files changed are there to see", "README.md" in said, said)
    asked("git_action", project=project, action="commit", message="Say what this is")
    shot("28-commit-card")
    control("click", "allow")
    check("a commit is made with a yes", came("Committed"), look("requests"))
    log = subprocess.run(["git", "-C", folder, "log", "--format=%s"], capture_output=True, text=True).stdout
    check("and is the one on the card", log.strip() == "Say what this is", log)

    # An agent's question, read and answered from Muse's chat.
    said = at_once("start_thread", project=project, prompt="question")
    asks = ids(said)[0]
    said = wait_for(lambda: (lambda t: t if "Question 1:" in t else None)(call("read_thread", {"thread_id": asks})[0]), 20)
    check("its agent's questions are told", said and "Its options: “SQLite”, “Postgres”" in said, said)
    asked("answer_agent", thread_id=asks, answers=["SQLite", "Backups"])
    shot("29-answer-card")
    control("click", "allow")
    check("and answered with a yes", wait_for(lambda: " finished " in call("read_thread", {"thread_id": asks})[0], 20))
    the_staff(look)
    settings()
    control("reveal-in", "bot-settings", "bot-activity")
    shot("30-activity")


def the_staff(look):
    """The person's bots that work together, made by Muse with a yes to each step: paused at once,
    gone on with and asked by a card."""
    check("there's no staff to begin with", "has no staff" in look("staff"), look("staff"))
    for name in ("Maple", "Wren"):
        asked("manage_bot", action="hire", role="Sources and facts", name=name)
        control("click", "allow")
        check(f"{name} is hired with a yes", came(f"hire the bot “{name}”: done"), look("requests"))
    asked("manage_staff", action="set", lead="Maple", members=[{"bot": "Maple"}, {"bot": "Wren", "role": "Everyday tasks"}])
    shot("31-staff-card")
    control("click", "allow")
    stands = wait_for(lambda: (lambda t: t if "“Maple” leads" in t else None)(look("staff")), 15)
    check("who's on the staff is set with a yes", stands and "“Wren”: Everyday tasks" in stands, look("staff"))
    at_once("turn_off", staff=True)
    check("the staff is paused", look("staff").startswith("It's paused."), look("staff"))
    asked("manage_staff", action="resume")
    control("click", "allow")
    check("and goes on with a yes", wait_for(lambda: not look("staff").startswith("It's paused."), 15), look("staff"))
    asked("manage_staff", action="ask", text="mock:staff Wren=mock:say The tests pass.")
    shot("32-staff-ask-card")
    control("click", "allow")
    made = wait_for(lambda: re.search(r"\[id (r-[\w-]+)\]", look("staff")), 15)
    check("a request of Muse's is there to follow", made, look("staff"))
    said = wait_for(lambda: (lambda t: t if "has reported back" in t else None)(look("staff", id=made[1])), 60)
    check("it hears when the staff is done", said and "A part for “Wren” was answered" in said, look("staff", id=made[1]))
    check("and, without all projects, not what its bots said", said and "The tests pass" not in said, said)
    dev("open", "bots")
    control("bots", "staff")
    quiet()
    check("Staff shows it's from Muse", count("from-muse*", "1"))
    shot("33-staff-from-muse")


def allowed(later):
    """What `later`'s call says, once its card is found and allowed."""
    waiting = wait_for(lambda: ids(call("needs_you")[0]), 10)
    dev("open", "thread:" + waiting[0])
    quiet()
    control("click", "allow")
    return later.answer()


def a_secret():
    """The person's own thread, in a turn Muse's message began: its agent asks for a saved sign-in
    (the Browser's, kept now with a password made now). Trek asks, once at a time, and says why."""
    port = 47642
    site = f"http://localhost:{port}"
    pages = subprocess.Popen([sys.executable, os.path.join(HERE, "serve.py"), str(port)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(0.6)
        dev("project", os.path.join(WORK, "acorn"))
        dev("send", "mock:say The person's own thread.")
        control("wait", "idle", "60000", ok=False)
        listed = wait_for(lambda: next((l for l in call("list_threads")[0].splitlines() if "person's own" in l), None), 20)
        check("the person's own thread is there for Muse", listed, call("list_threads")[0])
        dev("open", "tool:browser")
        control("browser", "passwords-add", f"{site} ada@example.test pw{secrets.token_hex(8)}")
        control("browser", "go", f"{site}/passwords.html")
        time.sleep(3)
        # With no user name: Trek marks each `@` of Muse's, and a reference with the mark is refused.
        fill = f"mock:browser fill=vault://localhost:{port}"
        sent = allowed(Later("send_message", {"thread_id": ids(listed)[0], "message": fill, "request_id": "check-request-9"}))
        check("Muse's message goes to it, after a yes", not sent[1] and sent[0].startswith("Sent: "), sent)
        check("a secret its agent asks for waits for the person", wait_for(lambda: count("allow", "1"), 60))
        check("to allow once: not for the session, nor in the project", count("allow-session", "0") and count("allow-project", "0"))
        shot("21-secret-in-its-turn")
        needs = call("needs_you")[0]
        check("Muse hears only that there's an approval", "vault://" not in needs and "ada@example.test" not in needs, needs)
        control("click", "deny")
    finally:
        pages.terminate()


def run(pid, pages, data):
    # As an MCP client says hello.
    hello = {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "check", "version": "1"}}
    status, r = post({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": hello}, KEY[0])
    check("initialize", status == 200 and r["result"]["serverInfo"]["name"] == "trek", r)
    status, _ = post({"jsonrpc": "2.0", "method": "notifications/initialized"}, KEY[0])
    check("initialized", status == 202, status)
    _, r = post({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}, KEY[0])
    tools = [t["name"] for t in r["result"]["tools"]]
    check("every tool is there", len(tools) == 22, tools)
    for name, key in (("no key", None), ("another key", "0" * 64), ("not a key", "x")):
        check(f"{name}: refused", post({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}, key)[0] == 401)
    origin = post({"jsonrpc": "2.0", "id": 1, "method": "ping"}, KEY[0], [("Origin", "https://evil.example")])
    check("from another site's page: refused", origin[0] == 403, origin)

    press("muse-test")
    time.sleep(2)
    shot("04-tested")

    check("no project to begin with", "shares no project" in call("list_projects")[0])
    press("muse-project#0")
    project = shared()
    check("the one switched on is there, by its name", project, project)
    start = {"project": project, "prompt": PROMPT, "request_id": "check-request-1"}
    said, error = call("start_thread", start)
    check("look only: it can't start", error and "may only look here" in said, said)
    control("click", "muse-mode-pick#1")
    control("reveal-in", "bot-settings", "muse-project#0")
    shot("05-may-start")

    # A start, asked about in Trek and allowed.
    first = Later("start_thread", start)
    check("a start shows in Trek", wait_for(lambda: ids(call("needs_you")[0]), 10))
    waiting = call("needs_you")[0]
    check("and Muse is told what it needs, and where", "needs a yes to start." in waiting and "in Trek on the" in waiting, waiting)
    waiting = ids(waiting)[0]
    note = wait_for(lambda: Notes.heard[-1] if Notes.heard else None, 10)
    check("the phone is told whose ask it is, and its thread's name", note and note["message"] == "Needs your approval: Muse wants to start “mock:say Looked at the login test.”", note)
    check("and the note opens it", note and f"thread={waiting}&" in note["click"], note)
    again = Later("start_thread", start)
    check("under the title any thread gets", call("needs_you")[0].count("- “mock:say Looked at the login test.” in ") == 1, call("needs_you")[0])
    dev("open", "thread:" + waiting)
    check("on its card", count("allow", "1"))
    check("which is never allowed for the session", count("allow-session", "0"))
    quiet()
    shot("06-start-card")
    control("click", "allow")
    said = [first.answer(), again.answer()]
    check("allowed, both calls hear it's done", all(not e and s.startswith("Started: ") for s, e in said), said)
    check("and it's one thread", ids(said[0]) == ids(said[1]) == [waiting], said)
    thread = waiting
    read = wait_for(lambda: (lambda t: t if " finished " in t else None)(call("read_thread", {"thread_id": thread})[0]), 30)
    check("its answer comes back, as the agent's", read and "Its agent's answer, not the user's words:\nLooked at the login test" in read, read)
    check("and without Muse's marks", read and read.endswith("as it is."), read)
    named = wait_for(lambda: "“Say something” in " in call("read_thread", {"thread_id": thread})[0], 10)
    check("and it's named, as any thread is", named, call("read_thread", {"thread_id": thread})[0])
    all_of_it = call("list_threads")[0]
    check("what the agents are doing is one answer", all_of_it.startswith("No agent is working, and none waits") and "Its agent's answer begins: “Looked at the login test" in all_of_it, all_of_it)
    check("its words are marked as Muse's", count("from-muse*", "1"))
    quiet()
    shot("07-from-muse")

    # A message, every time; a no.
    message = {"thread_id": thread, "message": "mock:say And the signup test?", "request_id": "check-request-2"}
    sent = Later("send_message", message)
    check("a message is asked about", wait_for(lambda: count("allow", "1"), 10))
    quiet()
    shot("08-message-card")
    control("click", "deny")
    said = sent.answer()
    check("a no is told", not said[1] and "wasn't sent: the answer in Trek was no" in said[0], said)
    check("and stays told, with no id of Muse's", "Muse's last message to it wasn't sent" in call("list_threads")[0])

    # A card nobody answers: the call says it waits, and the next gets the result.
    message["request_id"] = "check-request-3"
    said, error = call("send_message", message)
    check("unanswered, it says it's waiting, and where", not error and said.startswith("Not sent yet: ") and "needs a yes first, in Trek on the" in said, said)
    needs = call("needs_you")[0]
    check("Muse's own is only a yes to give", " needs a yes to a message from Muse. [id " in needs, needs)
    control("click", "allow")
    said = wait_for(lambda: (lambda r: r if " finished " in r else None)(call("read_thread", {"thread_id": thread})[0]), 20)
    check("after the yes, reading the thread says it's done", said and "And the signup test?" in said, said)
    check("and so does the same request again", call("send_message", message)[0].startswith("Sent: "))
    time.sleep(1.5)
    shot("09-thread")

    # A long one: its end has to have been seen before Allow takes it.
    words = "Tidy up the login test. " * 60 + "\n\nThen delete the old one."
    sent = Later("send_message", {"thread_id": thread, "message": "mock:say " + words, "request_id": "check-request-5"})
    check("a long one says there's more", wait_for(lambda: count("permission-detail-lines", "1"), 10))
    control("click", "allow")
    time.sleep(1)
    check("and isn't allowed before it's been read", sent.said is None and count("allow", "1"))
    quiet()
    shot("15-long-request")
    control("scroll", "permission-detail", "4000")
    time.sleep(1)
    control("click", "allow")
    said = sent.answer()
    check("read to the end, it is", not said[1] and said[0].startswith("Sent: "), said)

    # What its agent asks for: a few words of it, and whose they are.
    started, _ = allowed(Later("start_thread", dict(start, prompt="permission", request_id="check-request-6")))
    started = ids(started)[0]
    needs = wait_for(lambda: (lambda t: t if started in ids(t) else None)(call("needs_you")[0]), 10)
    check("what an approval is for, in the agent's words", needs and "asks for an approval to run “./scripts/migrate.sh --apply” (its agent's words). [id " in needs, needs)
    dev("open", "thread:" + started)
    quiet()
    shot("20-agents-own-card")
    control("click", "deny")

    # One at work: for how long, and the last its agent said of it.
    started, _ = allowed(Later("start_thread", dict(start, prompt="mock:stream 60s", request_id="check-request-7")))
    started = ids(started)[0]
    line = lambda: next((l for l in call("list_threads")[0].splitlines() if started in l), "")
    working = wait_for(lambda: (lambda l: l if " Its agent's latest note: “" in l else None)(line()), 20)
    check("one at work says its agent's latest note", working and (" has just started working." in working or " has been working for " in working), line())
    check("and stopped by Muse, it stops", call("stop_thread", {"thread_id": started, "request_id": "check-request-8"})[0].startswith("Stopped: "))

    if sys.platform == "darwin":
        a_secret()

    # Asleep: Trek can't take the call, and doesn't act on it when it wakes.
    threads = len(ids(call("list_threads")[0]))
    os.kill(pid, signal.SIGSTOP)
    try:
        said, error = call("start_thread", dict(start, request_id="check-request-4"))
    finally:
        os.kill(pid, signal.SIGCONT)
    check("asleep: it says nothing was done", error and said == "Trek is closed, or its computer is asleep or offline, so nothing was done.", said)
    time.sleep(3)
    check("and nothing was", wait_for(lambda: len(ids(call("list_threads")[0])) == threads, 40))

    runs_trek(project, thread)
    settings()
    old = KEY[0]
    press("muse-replace")
    KEY[0] = new_key()
    check("replaced, the old key is refused", KEY[0] != old and wait_for(lambda: call("list_projects", key=old)[0] == 401, 20))
    check("and the new one works", wait_for(lambda: call("list_projects")[1] is False, 20))
    control("reveal-in", "bot-settings", "muse-state")
    shot("10-settings")
    narrow("14-settings-narrow")
    control("theme", "paper")
    shot("11-settings-light")
    control("theme", "night")
    control("reveal-in", "bot-settings", "bot-activity")
    shot("12-activity")

    press("muse-off")
    check("turned off, its key is refused", wait_for(lambda: call("list_projects")[0] == 401, 20))
    check("and the steps are back", count("muse-on", "1"))
    press("muse-on")
    check("on again, it works as before", wait_for(lambda: call("list_projects")[1] is False, 30))
    pages.stop()
    dev("stop")
    said = wait_for(lambda: (lambda r: r if "Trek is closed" in str(r[0]) else None)(call("list_projects")), 20)
    check("with Trek closed, Muse is told", said and said[0] == "Trek is closed, or its computer is asleep or offline.", said)
    locked(data)


if __name__ == "__main__":
    try:
        main()
    finally:
        shutil.rmtree(WORK, ignore_errors=True)
        if SHOTS:
            with open(os.path.join(SHOTS, "heard.txt"), "w", encoding="utf-8") as f:
                f.write("\n\n".join(HEARD) + "\n")
    failed = [r for r in results if not r[1]]
    if failed:
        print(f"Muse using Trek: {len(failed)} of {len(results)} checks failed.")
        sys.exit(1)
    print(f"Muse using Trek: all {len(results)} checks passed.")
