#!/usr/bin/env python3
"""Muse's page in Bots (bots.md, "Muse"), against isolated Trek and a stand-in page (muse.html) on
loopback: nothing here goes to muse.ai. Run from the checkout after `trek-dev start`:

    python3 crates/trek-app/src/panels/browser/fixtures/muse_check.py [port]
    python3 crates/trek-app/src/panels/browser/fixtures/muse_check.py serve [port]   # only serve it

The stand-in is on 127.0.0.1 and its sign-in page on localhost: two sites, as Muse and Facebook
are. Signs in by a window and by a redirect, follows links out, downloads, asks for the
microphone, goes offline, turns dark and restarts Trek, and looks for the page where agents look.

Ends "Muse: all N checks passed." or what failed (exit 1).
"""

import json
import os
import subprocess
import sys
import threading
import time
import urllib.parse
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = subprocess.run(
    ["git", "-C", HERE, "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True
).stdout.strip()
DEV = [os.path.join(ROOT, ".agents/skills/verify-trek/scripts/trek-dev")]
SERVE = len(sys.argv) > 1 and sys.argv[1] == "serve"
PORT = int(sys.argv[-1]) if sys.argv[-1].isdigit() else 47631
SITE = f"http://127.0.0.1:{PORT}"
COOKIE = "muse_fixture=1; Max-Age=31536000; Path=/"
results = []

LOGIN = """<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width"><title>Sign in</title>
<style>:root{{color-scheme:light dark}}body{{font:15px -apple-system,sans-serif;display:grid;place-items:center;height:90vh}}form{{display:flex;flex-direction:column;gap:10px;width:260px}}input,button{{font:inherit;padding:9px 12px;border-radius:8px;border:1px solid #8886}}button{{background:#1b74e4;color:#fff;border:0}}</style>
<form onsubmit="go();return false"><h2>Sign in (stand-in)</h2><input placeholder="Email" autocomplete=off><button id=go>Continue</button><a id=help href="https://example.com/help">Need help?</a></form>
<script>const next={next};function go(){{ if({popup}&&window.opener){{opener.postMessage('signed-in','{site}');window.close()}}else location.href=next }}</script>"""


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=HERE, **k)

    def log_message(self, *a):
        pass

    def page(self, body, status=200, headers=()):
        data = body.encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        for k, v in headers:
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        query = urllib.parse.parse_qs(url.query)
        if url.path == "/":
            with open(os.path.join(HERE, "muse.html"), encoding="utf-8") as f:
                return self.page(f.read())
        if url.path == "/login":
            return self.page(
                LOGIN.format(
                    next=json.dumps(query.get("next", [SITE])[0]),
                    popup="true" if "popup" in query else "false",
                    site=SITE,
                )
            )
        if url.path in ("/signed-in", "/signed-out"):
            cookie = COOKIE if url.path == "/signed-in" else "muse_fixture=; Max-Age=0; Path=/"
            return self.page("", 302, [("Location", "/"), ("Set-Cookie", cookie)])
        if url.path == "/share.html":
            return self.page("<!doctype html><title>Shared chat</title><h1 id=shared>Shared chat</h1>")
        if url.path == "/download":
            body = b"Release notes (stand-in)\n"
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="release-notes.txt"')
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            return self.wfile.write(body)
        self.page("not found", 404)


class Server(ThreadingHTTPServer):
    """One that's gone once it's stopped: a connection WebKit opened ahead of its next request
    would otherwise still be answered."""

    def __init__(self, *a):
        self.open = set()
        super().__init__(*a)

    def process_request(self, request, address):
        self.open.add(request)
        super().process_request(request, address)

    def shutdown_request(self, request):
        self.open.discard(request)
        super().shutdown_request(request)

    def stop(self):
        self.shutdown()
        self.server_close()
        for request in list(self.open):
            self.shutdown_request(request)


def serve():
    httpd = Server(("127.0.0.1", PORT), Handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    return httpd


def dev(*args, ok=True):
    out = subprocess.run([*DEV, *args], capture_output=True, text=True, cwd=ROOT)
    if ok and out.returncode != 0:
        raise RuntimeError(f"trek-dev {' '.join(args)}: {out.stdout.strip()} {out.stderr.strip()}")
    return out.stdout


def control(*args, ok=True):
    return dev("control", "--timeout", "60", *args, ok=ok)


def count(element, n):
    """Whether `n` ("1", "2+") of `element` are on screen, within a moment."""
    return wait_for(lambda: control("count", element, n) is not None, 5)


def shot_dir():
    return os.path.join(json.loads(dev("status"))["runtime_dir"], "shot")


def state(of="muse"):
    control(of, "state")
    with open(os.path.join(shot_dir(), "browser.json")) as f:
        return json.load(f)


def js(expr):
    control("muse", "eval", expr)
    with open(os.path.join(shot_dir(), "browser-eval.json")) as f:
        return json.load(f)


def wait_for(pred, secs=20):
    end = time.time() + secs
    while time.time() < end:
        try:
            got = pred()
            if got:
                return got
        except Exception:
            pass
        time.sleep(0.4)
    return None


def check(name, ok, detail=""):
    results.append((name, bool(ok)))
    print(("ok   " if ok else "FAIL ") + name + (f": {detail}" if detail and not ok else ""), flush=True)


def settled(path="/"):
    return wait_for(lambda: (lambda s: s if s["url"].startswith(SITE + path) and not s["loading"] else None)(state()))


def muse_row():
    """Its row in the list: other bots may be in this data folder too."""
    with open(os.path.join(json.loads(dev("status"))["data_dir"], "bots", "bots.json"), encoding="utf-8") as f:
        bots = json.load(f)
    bots = bots if isinstance(bots, list) else bots["bots"]
    return "bot-row-" + next(b["id"] for b in bots if b["platform"] == "muse")


def said(words):
    """The lines of isolated Trek's log with `words` in them."""
    with open(os.path.join(json.loads(dev("status"))["runtime_dir"], "trek.log"), encoding="utf-8") as f:
        return [line for line in f if words in line]


def outside():
    """What was sent to the default browser (isolated Trek only says so in its log)."""
    return [line.split("browser: ", 1)[1].split(" opens in")[0] for line in said("opens in the default browser")]


def main():
    httpd = serve()
    control("tools", "off")
    control("bots", "muse", SITE + "/")
    # A run before this one left it signed in.
    if settled() and js("window.__check.signedIn"):
        js("document.getElementById('leave').click(), 1")
        wait_for(lambda: js("window.__check.signedIn") is False)
    check("the page opens in Bots, signed out", settled() and js("window.__check.signedIn") is False)
    check("its row and its page are there", count("bot-row-*", "1+") and count("muse-page", "1"))
    check("it has none of the Browser's head", count("browser-new-tab", "0"))

    js("popup(), 1")
    sheet = wait_for(lambda: (lambda s: s if s["all_tabs"][-1]["sheet"] and "login" in s["url"] else None)(state()))
    check("a sign-in window opens as a sheet over it", sheet)
    js("go(), 1")
    check("it signs in and closes", wait_for(lambda: state()["tabs"] == 1 and js("window.__check.signedIn") is True))

    js("document.getElementById('leave').click(), 1")
    wait_for(lambda: js("window.__check.signedIn") is False)
    js("redirect(), 1")
    away = wait_for(lambda: (lambda s: s if "localhost" in s["url"] and not s["loading"] else None)(state()))
    check("a sign-in page takes its place, named, with the way back", away and count("site-bar", "1"))
    js("go(), 1")
    check("and comes back signed in", settled() and wait_for(lambda: js("window.__check.signedIn") is True))
    check("the bar goes", count("site-bar", "0"))

    before = len(outside())
    for link in ("link", "blank", "shim"):
        js(f"document.getElementById('{link}').click(), 1")
        time.sleep(0.6)
    js("window.open('https://example.com/opened'), 1")
    time.sleep(1)
    sent = outside()[before:]
    check("links out go to the default browser", len(sent) == 4, json.dumps(sent))
    check("and the page stays", state()["tabs"] == 1 and state()["url"].startswith(SITE))

    js("document.getElementById('own').click(), 1")
    own = wait_for(lambda: (lambda s: s if s["url"].endswith("/share.html") else None)(state()))
    check("a page of its own opens over it, with the way back", own and count("site-back", "1"))
    control("click", "site-back")
    check("back to the chat", wait_for(lambda: state()["tabs"] == 1 and state()["url"] == SITE + "/"))

    js("document.getElementById('download').click(), 1")
    saved = os.path.join(json.loads(dev("status"))["runtime_dir"], "data", "downloads", "release-notes.txt")
    check("a file downloads", wait_for(lambda: os.path.exists(saved)), saved)

    js("mic(), 1")
    check("the microphone is asked for", count("browser-ask-yes", "1"))
    control("click", "browser-ask-no")
    check("and refused", wait_for(lambda: js("window.__check.mic") == "NotAllowedError"))

    dev("open", "basecamp")
    check("another page of Trek's hides it", state()["view_shown"] is False)
    dev("open", "bots")
    check("and Bots brings it back as it was", wait_for(lambda: state()["view_shown"] is True and state()["tabs"] == 1))

    # Where the agents' browser tools look, there's no such page.
    control("tools", "browser")
    time.sleep(1.5)
    tabs = state("browser")["all_tabs"]
    check("the Browser the agents use has none of it", tabs and not any(SITE in (t["url"] or "") for t in tabs), json.dumps([t["url"] for t in tabs]))
    control("tools", "off")

    httpd.stop()
    control("click", "muse-reload")
    off = wait_for(lambda: (lambda s: s if s["failed"] else None)(state()), 30)
    check("offline, Trek's page says so", off, json.dumps(off and off["why"]))
    check("with no new tab to offer", js("document.getElementById('home').hidden") is True)
    httpd = serve()
    js("document.getElementById('retry').click(), 1")
    check("and Try again loads it", settled() and wait_for(lambda: js("window.__check.signedIn") is True))

    control("resize", "800", "620")
    check("a narrow window is the page's, the list a click away", count("bot-list", "0") and count("muse-page", "1"))
    control("click", "bot-list-open")
    check("and the list takes its place", count("bot-list", "1") and count("muse-page", "0"))
    control("click", muse_row())
    check("until Muse is picked in it", count("bot-list", "0") and count("muse-page", "1"))
    control("resize", "1280", "820")
    check("with room, both are there", count("bot-list", "1") and count("bot-list-open", "0"))
    control("click", "bot-settings-open")
    check("its settings take the page's place", wait_for(lambda: state()["view_shown"] is False))
    control("click", "bot-settings-close")
    check("and give it back", wait_for(lambda: state()["view_shown"] is True))

    for theme, dark in (("paper", False), ("night", True)):
        control("theme", theme)
        check(f"the page is {'dark' if dark else 'light'} with {theme}", wait_for(lambda: js("matchMedia('(prefers-color-scheme: dark)').matches") is dark))

    dev("stop")
    dev("start", "--no-build")
    dev("open", "bots")
    control("click", muse_row())
    check("still signed in after a restart", settled() and wait_for(lambda: js("window.__check.signedIn") is True))

    # Removed with its page open: its data is emptied at once, and its folder goes when the system
    # lets go of it, at Trek's next start if not before.
    left = os.path.join(json.loads(dev("status"))["runtime_dir"], "data", "bots", "profiles-left.json")
    control("click", "bot-settings-open")
    control("reveal-in", "bot-settings", "bot-remove")
    control("click", "bot-remove")
    control("click", "bot-remove")
    check("removing it takes its page", wait_for(lambda: count("muse-page", "0")))
    check("and its sign-in", wait_for(lambda: not os.path.exists(left) or said("browser data is emptied")))
    control("bots", "muse", SITE + "/")
    check("added again, it's signed out", settled() and js("window.__check.signedIn") is False)
    dev("stop")
    dev("start", "--no-build")
    check("and its folder is gone after a restart", wait_for(lambda: not os.path.exists(left)))

    failed = [r for r in results if not r[1]]
    if failed:
        print(f"Muse: {len(failed)} of {len(results)} checks failed.")
        sys.exit(1)
    print(f"Muse: all {len(results)} checks passed.")


if __name__ == "__main__":
    if SERVE:
        serve()
        print(SITE + "/", flush=True)
        while True:
            time.sleep(3600)
    main()
