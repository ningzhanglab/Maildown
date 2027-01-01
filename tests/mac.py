#!/usr/bin/env python3
"""End-to-end check of the debug app on a Mac, against a local fake mailbox.

    cargo build && scripts/bundle.sh target/debug/maildown && codesign --force --sign - dist/Maildown.app
    python3 tests/mac.py

It covers what Linux cannot: Mac pop-ups, load failures, web storage, sleeping and quitting.
Nothing here uses a real mailbox. Settings go to a temporary folder.
"""
import http.server
import json
import os
import socket
import subprocess
import sys
import tempfile
import threading
import time
import traceback
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "dist/Maildown.app/Contents/MacOS/Maildown"
SHOTS = ROOT / "dist/screenshots"
HOME = Path(tempfile.mkdtemp())
DATA = HOME / "Library/Application Support/MailShelf"
DATA.mkdir(parents=True)
SHOTS.mkdir(parents=True, exist_ok=True)
WROTE = "<script>document.querySelector('textarea').dispatchEvent(new InputEvent('input', { bubbles: true }))</script>"
PAGES = {
    "/draft": "<title>Draft</title><textarea style='width:500px;height:200px'>An unfinished message</textarea>" + WROTE,
    "/new": "<title>New</title><div contenteditable style='width:500px;height:300px'></div>",
    "/search": "<title>Search</title><input aria-label='Search mail' value='budget'>",
    "/done": "<title>Done</title><script>setTimeout(() => window.close(), 1500)</script>",
    "/writing": "<title>Writing</title><textarea style='width:500px;height:200px'>Dear all</textarea>" + WROTE + "<script>setInterval(() => fetch('/autosave'), 1000)</script>",
    "/finished": "<title>Finished</title><textarea style='width:500px;height:40px'>Sent soon</textarea>" + WROTE + "<script>setTimeout(() => document.querySelector('textarea').remove(), 15000)</script>",
    "/release": '{"tag_name": "v9999.1.0"}',
    "/bridge": "<title>Bridge</title><script>fetch('/bridge-' + typeof window.ipc)</script>",
}
hits, output, failures = {}, [], []


def check(name, passed, detail=""):
    print("PASS" if passed else "FAIL", name, "" if passed else detail, flush=True)
    if not passed:
        failures.append(name)
        # Shown on the pull request, where the log is not.
        print(f"::error title=Mac test::{name} {str(detail)[-700:]}".replace("\n", " "), flush=True)


class Site(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        hits.setdefault(self.path, []).append(self.headers.get("Cookie") or "")
        hits.setdefault("agent", []).append(self.headers.get("User-Agent") or "")
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        if self.path in ("/a", "/b"):
            self.send_header("Set-Cookie", f"who={self.path[1]}; Max-Age=99999")
        self.end_headers()
        self.wfile.write(PAGES.get(self.path, "<title>Inbox</title><p>Inbox").encode())


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
server.handle_error = lambda *_: None
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f"http://127.0.0.1:{server.server_port}"


def mailbox(path, **more):
    return dict(id=str(uuid.uuid4()), name=path[1:], type="custom", group="工作", color="#5b7f9c", mode="inside", url=BASE + path) | more


def config():
    return json.loads((DATA / "mailboxes.json").read_text())


def until(test, wait=15):
    end = time.time() + wait
    while time.time() < end:
        if test():
            return True
        time.sleep(.2)
    return bool(test())


def start(*items, **env):
    if items:
        (DATA / "mailboxes.json").write_text(json.dumps(dict(items=items, selected=items[0]["id"], pendingDelete=[], lang="en")))
    first = config()["items"][0]["url"].removeprefix(BASE)
    seen = len(hits.get(first, []))
    app = subprocess.Popen([APP], env={**os.environ, "HOME": str(HOME), "CFFIXED_USER_HOME": str(HOME), **env},
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=sys.stderr, text=True)
    threading.Thread(target=lambda: output.extend(line.strip() for line in app.stdout), daemon=True).start()
    if first.startswith("/") and not until(lambda: len(hits.get(first, [])) > seen, 40):
        print("The first page was never requested", app.poll(), output[-5:], flush=True)
    time.sleep(2)
    return app


def stop(app):
    if app.poll() is None:
        app.kill()
    app.wait()


def do(app, name, arg=None, wait=1.5):
    app.stdin.write(json.dumps({"do": name, "arg": arg}) + "\n")
    app.stdin.flush()
    time.sleep(wait)


def ask(app, where, script):
    count = len(output)
    do(app, where, script, 0)
    until(lambda: any(line.startswith("JS ") for line in output[count:]), 5)
    found = [line[3:] for line in output[count:] if line.startswith("JS ")]
    return json.loads(found[0]) if found and found[0] else None


def press(app, text):
    """Press a button of the interface by its text."""
    return ask(app, "ui", f"(() => {{ const b = [...document.querySelectorAll('button')].find((b) => b.textContent === {json.dumps(text)}); b?.click(); return Boolean(b) }})()")


def shot(name):
    subprocess.run(["screencapture", "-x", str(SHOTS / f"{name}.png")], check=False)


def pages():
    """Web page processes of every app. Nothing else on the test machine should start or stop any."""
    found = subprocess.run(["pgrep", "-f", "com.apple.WebKit.WebContent"], capture_output=True, text=True).stdout.split()
    return len(found)


def pids():
    return set(subprocess.run(["pgrep", "-f", "com.apple.WebKit.WebContent"], capture_output=True, text=True).stdout.split())


def describe():
    """Age and memory of each web page process."""
    found = subprocess.run("ps -axo etime=,rss=,comm= | grep WebKit.WebContent | grep -v grep | awk '{print $1, int($2/1024) \"MB\"}'", shell=True, capture_output=True, text=True)
    return found.stdout.split("\n")[:-1]


def quits(app, wait=8):
    return until(lambda: app.poll() is not None, wait)


def system_quit(app):
    """What Quit in the Dock does."""
    script = f"ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier({app.pid}).terminate"
    return subprocess.run(["osascript", "-l", "JavaScript", "-e", script], capture_output=True, text=True)


def slept(m):
    return output.count(f"SLEEP {m['id']}")


def sign_ins():
    a, b = mailbox("/a"), mailbox("/b")
    app = start(a, b)
    do(app, "select", b["id"], 3)
    do(app, "reload", wait=2)
    check("mailboxes do not share sign-ins", hits["/b"][0] == "" and hits["/b"][-1] == "who=b", hits.get("/b"))
    check("pages are told the Safari version", "Version/" in hits["agent"][-1] and "Safari/" in hits["agent"][-1], hits["agent"][-1])
    check("the list is drawn", ask(app, "ui", "document.querySelectorAll('#list .box').length") == 2)
    shot("sidebar")
    system_quit(app)
    check("it quits when asked to", quits(app), output[-3:])
    stop(app)
    app = start()
    do(app, "select", a["id"], 2)
    check("sign-in survives a restart", hits["/a"][-1] == "who=a", hits["/a"])
    do(app, "remove", b["id"], 0)
    check("a deleted mailbox's sign-in data is removed while the app runs", until(lambda: config()["pendingDelete"] == [], 70), config())
    do(app, "remove", a["id"], 0)
    check("also for the mailbox on screen", until(lambda: config()["pendingDelete"] == [], 70), config())
    stop(app)


def links():
    a = mailbox("/bridge")
    app = start(a)
    check("mail pages cannot reach the app", until(lambda: "/bridge-undefined" in hits), [k for k in hits if "bridge" in k])
    other = f"http://localhost:{server.server_port}/other"
    do(app, "page", f"location.href = '{other}'", 3)
    check("leaving the mail site opens the default browser", output.count(f"OUTSIDE {other}") == 1, output[-4:])
    check("the mailbox goes back to its own page", ask(app, "page", "location.pathname") == "/bridge")
    do(app, "page", "window.open('/draft', '', 'width=500,height=400'); 1", 3)
    check("a pop-up shows its domain in the title", "POPUP 127.0.0.1 — Draft" in output, output[-4:])
    shot("popup")
    stop(app)
    app = start(a)
    do(app, "page", "window.open('/done', '', 'width=500,height=400'); 1", 1)
    opened = until(lambda: "POPUP 127.0.0.1 — Done" in output, 5)
    check("a pop-up closes when its page asks to", opened and until(lambda: ask(app, "windows", "") == 1, 8), (output[-4:], ask(app, "windows", "")))
    stop(app)


def failing():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    broken = mailbox("/x", url=f"http://127.0.0.1:{port}/")
    app = start(mailbox("/a"), broken)
    do(app, "select", broken["id"], 0)
    check("a page that can't connect is reported right away", until(lambda: f"FAIL {broken['id']} offline" in output, 5), output[-3:])
    time.sleep(1)
    shot("offline")
    stop(app)


def sleeping():
    until(lambda: pages() == 0, 60)  # left over from the app killed before
    before = pages()
    a, draft, new, search = mailbox("/a"), mailbox("/draft"), mailbox("/new"), mailbox("/search")
    app = start(a, draft, new, search, MAILDOWN_MINUTE="3")
    for m in (draft, new, search):
        do(app, "select", m["id"], 3)
    check("mailboxes you switch away from go to sleep", until(lambda: slept(a) == 1), output[-4:])
    check("drafts keep mailboxes awake", slept(draft) == slept(new) == 0, output[-4:])
    check("sleeping ends the web process", until(lambda: pages() == before + 4, 20), (before, pages()))
    visits = len(hits["/a"])
    do(app, "select", a["id"], 3)
    check("it wakes up signed in", len(hits["/a"]) == visits + 1 and hits["/a"][-1] == "who=a", hits["/a"][-2:])
    check("words in a search box do not keep one awake", until(lambda: slept(search) == 1, 25), output[-4:])
    do(app, "occlude", True, 0)
    check("the current one sleeps when out of sight for long", until(lambda: slept(a) == 2, 45), output[-4:])
    do(app, "occlude", False, 0)
    check("it is back when the window shows", until(lambda: len(hits["/a"]) == visits + 2, 10), len(hits["/a"]))
    visits = len(hits["/a"])
    stop(app)
    app = start(a, MAILDOWN_MINUTE="0.1")
    first = pids()
    time.sleep(5)
    do(app, "unused", wait=0)
    check("one left open for long is opened afresh", until(lambda: f"REFRESH {a['id']}" in output and len(hits["/a"]) == visits + 2, 15), (output[-3:], len(hits["/a"]) - visits))
    check("the old web process really ends", until(lambda: len(pids() & first) <= 1, 15), (sorted(first), sorted(pids()), describe()))
    stop(app)
    left = until(lambda: pages() == before, 30)

    app = start(a, MAILDOWN_MINUTE="3")
    running = describe()
    visits = len(hits["/a"])
    do(app, "hide", wait=0)
    check("with the window closed, everything is released", until(lambda: "UI CLOSED" in output, 30) and until(lambda: pages() == before, 60), dict(before=before, left=left, running=running, now=describe(), closed="UI CLOSED" in output))
    do(app, "reveal", wait=4)
    check("everything is back when the window opens", len(hits["/a"]) == visits + 1 and ask(app, "ui", "document.querySelectorAll('#list .box').length") == 1)
    shot("reopened")
    stop(app)


def aside():
    a, writing, finished = mailbox("/a"), mailbox("/writing"), mailbox("/finished")
    app = start(writing, finished, a, MAILDOWN_MINUTE="3")
    do(app, "select", finished["id"], 3)
    do(app, "select", a["id"], 0)
    check("a mailbox kept awake is taken out of the window", until(lambda: f"ASIDE {writing['id']}" in output and f"ASIDE {finished['id']}" in output), output[-4:])
    width = ask(app, "page", "innerWidth")
    saves = len(hits["/autosave"])
    check("it can still save your draft", until(lambda: len(hits["/autosave"]) >= saves + 5, 20), len(hits["/autosave"]) - saves)
    check("it sleeps once the draft is gone", until(lambda: slept(finished) == 1, 40) and slept(writing) == 0, output[-4:])
    state = "[document.querySelector('textarea').value, innerWidth, document.visibilityState].join()"
    do(app, "select", writing["id"], 2)
    check("it is back in place when you return", ask(app, "page", state) == f"Dear all,{width},visible", ask(app, "page", state))
    shot("put-back")
    count = output.count(f"ASIDE {writing['id']}")
    do(app, "hide", wait=0)
    check("closing the window takes it out too", until(lambda: output.count(f"ASIDE {writing['id']}") == count + 1, 15), output[-4:])
    do(app, "reveal", wait=2)
    check("and opening it puts it back", ask(app, "page", state) == f"Dear all,{width},visible" and slept(writing) == 0, ask(app, "page", state))
    for _ in range(10):
        do(app, "select", a["id"], 4)
        do(app, "select", writing["id"], .5)
    check("going back and forth is safe", app.poll() is None and ask(app, "page", state) == f"Dear all,{width},visible", (app.poll(), ask(app, "page", state)))
    do(app, "select", a["id"], 6)
    do(app, "remove", writing["id"], 0)
    check("one taken out can be deleted", until(lambda: config()["pendingDelete"] == [], 70) and app.poll() is None, config())
    stop(app)


def updates():
    app = start(mailbox("/a"), MAILDOWN_RELEASES=BASE + "/release", MAILDOWN_MINUTE="3")
    check("a new version is found", until(lambda: config()["latest"] == "9999.1.0"), config())
    time.sleep(1)
    shot("new-version")
    check("the notice opens the download page", press(app, "Version 9999.1.0 is out")
          and until(lambda: "OUTSIDE https://github.com/ningzhanglab/Maildown/releases/latest" in output, 5), output[-3:])
    stop(app)


for group in (sign_ins, links, failing, sleeping, aside, updates):
    try:
        group()
    except Exception:
        check(f"{group.__name__} ran to the end", False, traceback.format_exc())
    subprocess.run(["pkill", "-9", "-f", str(APP)], check=False)
    time.sleep(1)
print(f"::notice title=Mac test::{len(failures)} failed: {failures}")
sys.exit(1 if failures else 0)
