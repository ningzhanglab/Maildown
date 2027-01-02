#!/usr/bin/env python3
"""End-to-end check of the debug app on Windows, against a local fake mailbox.

    cargo build && python tests/windows.py

Nothing here uses a real mailbox. Settings go to a temporary folder. Screenshots need Pillow.
It presses keys and saves one small file to Downloads, so leave the PC alone while it runs.
"""
import ctypes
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
APP = ROOT / "target/debug/maildown.exe"
SHOTS = ROOT / "dist/screenshots"
LOCAL = Path(tempfile.mkdtemp())
DATA = LOCAL / "Maildown"
DATA.mkdir()
SHOTS.mkdir(parents=True, exist_ok=True)
WROTE = "<script>document.querySelector('textarea').dispatchEvent(new InputEvent('input', { bubbles: true }))</script>"
PAGES = {
    "/draft": "<title>Draft</title><textarea style='width:500px;height:200px'>An unfinished message</textarea>" + WROTE,
    "/new": "<title>New</title><div contenteditable style='width:500px;height:300px'></div>",
    "/search": "<title>Search</title><input aria-label='Search mail' value='budget'>",
    "/done": "<title>Done</title><script>setTimeout(() => window.close(), 1500)</script>",
    "/release": '{"tag_name": "v9999.1.0"}',
    "/bridge": "<title>Bridge</title><script>fetch('/bridge-' + typeof window.ipc); try { window.chrome?.webview?.postMessage(JSON.stringify({ do: 'collapse' })) } catch {}</script>",
    "/school": "<title>School</title><p>Sign in",
    "/passing": "<title>Passing</title><script>setTimeout(() => { location = 'http://127.0.0.1:PORT/inbox' }, 500)</script>",
    "/ask": "<title>Ask</title><script>navigator.geolocation.getCurrentPosition(() => fetch('/place-given'), () => fetch('/place-refused')); Notification.requestPermission().then((a) => fetch('/notify-' + a))</script>",
}
hits, output, failures = {}, [], []
user32 = ctypes.windll.user32


def check(name, passed, detail=""):
    print("PASS" if passed else "FAIL", name, "" if passed else detail, flush=True)
    if not passed:
        failures.append(name)
        # Shown on the pull request, where the log is not.
        if os.environ.get("GITHUB_ACTIONS"):
            print(f"::error title=Windows test::{name} {str(detail)[-700:]}".replace("\n", " "), flush=True)


class Site(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        hits.setdefault(self.path, []).append(self.headers.get("Cookie") or "")
        hits.setdefault("agent", []).append(self.headers.get("User-Agent") or "")
        # Like a school mailbox that sends you to the school's own sign-in site first.
        away = {"/sign-in": "/school", "/through": "/passing"}.get(self.path)
        if away:
            self.send_response(302)
            self.send_header("Location", f"http://localhost:{PORT}{away}")
            self.end_headers()
            return
        self.send_response(404 if self.path == "/favicon.ico" else 200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        if self.path in ("/a", "/b"):
            self.send_header("Set-Cookie", f"who={self.path[1]}; Max-Age=99999")
        if self.path == "/slow":
            self.send_header("Content-Disposition", f'attachment; filename="slow-{ATTACHMENT}"')
            self.end_headers()
            for _ in range(60):
                self.wfile.write(b"x" * 1000)
                self.wfile.flush()
                time.sleep(.5)
            return
        if self.path == "/attachment":
            self.send_header("Content-Disposition", f'attachment; filename="{ATTACHMENT}"')
        self.end_headers()
        self.wfile.write(PAGES.get(self.path, "<title>Inbox</title><p>Inbox").replace("PORT", str(PORT)).encode())


ATTACHMENT = f"maildown-test-{uuid.uuid4().hex[:8]}.txt"
server = http.server.ThreadingHTTPServer(("0.0.0.0", 0), Site)
server.handle_error = lambda *_: None
PORT = server.server_port
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f"http://127.0.0.1:{PORT}"


def mailbox(path, **more):
    return dict(id=str(uuid.uuid4()), name=path[1:], type="custom", group="工作", color="#5b7f9c", mode="inside", url=BASE + path) | more


def config():
    return json.loads((DATA / "mailboxes.json").read_text(encoding="utf-8"))


def until(test, wait=15):
    end = time.time() + wait
    while time.time() < end:
        if test():
            return True
        time.sleep(.2)
    return bool(test())


def start(*items, **env):
    if items:
        (DATA / "mailboxes.json").write_text(json.dumps(dict(items=items, selected=items[0]["id"], pendingDelete=[], lang="en")), encoding="utf-8")
    output.clear()
    app = subprocess.Popen([APP], env={**os.environ, "LOCALAPPDATA": str(LOCAL), **env},
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=sys.stderr, text=True, encoding="utf-8")
    threading.Thread(target=lambda: output.extend(line.strip() for line in app.stdout), daemon=True).start()
    if not until(lambda: ask(app, "ui", "document.querySelectorAll('.box').length") is not None, 60):
        print("The interface never answered", app.poll(), output[-5:], flush=True)
    time.sleep(3)
    return app


def stop(app):
    if app.poll() is None:
        app.kill()
    app.wait()
    until(lambda: not engines(), 20)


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


def keys(*codes):
    """Press keys together, like a person would."""
    for code in codes:
        user32.keybd_event(code, 0, 0, 0)
    for code in reversed(codes):
        user32.keybd_event(code, 0, 2, 0)
    time.sleep(1.5)


def shot(name):
    try:
        from PIL import ImageGrab
        ImageGrab.grab(all_screens=True).save(SHOTS / f"{name}.png")
    except Exception as error:
        print("No screenshot:", error, flush=True)


def engines():
    """The WebView2 processes that use this test's folder, as (id, type, MB)."""
    script = "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Select-Object ProcessId,CommandLine,PrivatePageCount | ConvertTo-Json -Compress"
    text = subprocess.run(["powershell", "-NoProfile", "-Command", script], capture_output=True, text=True).stdout.strip()
    rows = json.loads(text) if text else []
    found = []
    for row in rows if isinstance(rows, list) else [rows]:
        line = row["CommandLine"] or ""
        if str(LOCAL).lower() in line.lower() or LOCAL.name.lower() in line.lower():
            kind = line.split("--type=")[1].split()[0].strip('"') if "--type=" in line else "browser"
            found.append((row["ProcessId"], kind, row["PrivatePageCount"] // 2**20))
    return found


def pages():
    return {pid for pid, kind, _ in engines() if kind == "renderer"}


def slept(m):
    return output.count(f"SLEEP {m['id']}")


def close_window(app):
    """What clicking the close button does."""
    user32.PostMessageW(window(app), 0x10, 0, 0)


def window(app):
    found = []
    kind = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

    def each(handle, _):
        pid = ctypes.c_ulong()
        user32.GetWindowThreadProcessId(ctypes.c_void_p(handle), ctypes.byref(pid))
        title = ctypes.create_unicode_buffer(100)
        user32.GetWindowTextW(ctypes.c_void_p(handle), title, 100)
        if pid.value == app.pid and title.value == "Maildown" and user32.IsWindowVisible(ctypes.c_void_p(handle)):
            found.append(handle)
        return True
    user32.EnumWindows(kind(each), 0)
    return ctypes.c_void_p(found[0]) if found else None


def sign_ins():
    a, b = mailbox("/a"), mailbox("/b")
    app = start(a, b)
    do(app, "select", b["id"], 3)
    do(app, "reload", wait=2)
    check("mailboxes do not share sign-ins", hits["/b"][0] == "" and hits["/b"][-1] == "who=b", hits.get("/b"))
    check("pages are told the real browser version", "Chrome/" in hits["agent"][-1] and "Edg/" in hits["agent"][-1], hits["agent"][-1])
    check("the list is drawn", ask(app, "ui", "document.querySelectorAll('#list .box').length") == 2)
    shot("sidebar")
    profiles = [p.name for p in (DATA / "WebView2/EBWebView").iterdir() if p.is_dir() and b["id"].replace("-", "") in p.name.lower()]
    check("each mailbox has its own folder", len(profiles) == 1, sorted(p.name for p in (DATA / "WebView2/EBWebView").iterdir()))
    second = subprocess.run([APP], env={**os.environ, "LOCALAPPDATA": str(LOCAL)}, stdin=subprocess.DEVNULL, timeout=20)
    check("opening it twice keeps one window", second.returncode == 0 and app.poll() is None)
    close_window(app)
    check("closing the window quits", until(lambda: app.poll() is not None, 10) and app.poll() == 0, app.poll())
    check("no web process is left", until(lambda: not engines(), 20), engines())
    app = start()
    do(app, "select", a["id"], 2)
    check("sign-in survives a restart", hits["/a"][-1] == "who=a", hits["/a"])
    do(app, "select", b["id"], 2)
    do(app, "remove", b["id"], 0)
    check("sign-in data of a deleted mailbox is cleared while the app runs", until(lambda: ask(app, "ui", "document.getElementById('note').textContent") == "Sign-in data cleared.", 30), output[-4:])
    close_window(app)
    until(lambda: app.poll() is not None, 10)
    stop(app)
    app = start()
    check("its folder is gone after a restart", until(lambda: config()["pendingDelete"] == [], 30)
          and not any(b["id"].replace("-", "") in p.name.lower() for p in (DATA / "WebView2/EBWebView").iterdir()), (config()["pendingDelete"], sorted(p.name for p in (DATA / "WebView2/EBWebView").iterdir())))
    stop(app)


def links():
    a = mailbox("/bridge")
    app = start(a)
    check("mail pages cannot reach the app", until(lambda: "/bridge-undefined" in hits) and not config()["collapsed"], [k for k in hits if "bridge" in k])
    other = f"http://localhost:{PORT}/other"
    do(app, "page", f"location.href = '{other}'", 3)
    check("leaving the mail site opens the default browser", output.count(f"OUTSIDE {other}") == 1, output[-4:])
    check("the mailbox goes back to its own page", ask(app, "page", "location.pathname") == "/bridge")
    do(app, "page", "location.href = 'mailto:x@example.com'", 2)
    check("mailto links leave the app once", output.count("OUTSIDE mailto:x@example.com") == 1, output[-4:])
    do(app, "page", "(window.open('https://example.com/x'), 1)", 2)
    check("links to new windows open in the default browser", output.count("OUTSIDE https://example.com/x") == 1 and ask(app, "windows", "") == 1, output[-4:])
    do(app, "page", "(window.open('/draft', '', 'width=500,height=400'), 1)", 3)
    check("a pop-up shows its domain in the title", "POPUP 127.0.0.1 — Draft" in output, output[-4:])
    shot("popup")
    stop(app)
    app = start(a)
    do(app, "page", "(window.open('/done', '', 'width=500,height=400'), 1)", 1)
    opened = until(lambda: "POPUP 127.0.0.1 — Done" in output, 5)
    check("a pop-up closes when its page asks to", opened and until(lambda: ask(app, "windows", "") == 1, 8), output[-4:])
    stop(app)


def signing_in():
    d, through, asks = mailbox("/sign-in"), mailbox("/through"), mailbox("/ask")
    app = start(d, through, asks)
    check("a school sign-in page stays in the app", ask(app, "page", "location.pathname") == "/school" and not any("/school" in line for line in output), output)
    shot("school")
    do(app, "page", "(window.open('/second-step', '', 'width=500,height=400'), 1)", 3)
    check("so does a window it opens", "POPUP localhost — Inbox" in output and "/second-step" in hits, output[-4:])
    do(app, "select", through["id"], 4)
    check("sign-in leads to the mailbox", ask(app, "page", "location.host + location.pathname") == f"127.0.0.1:{PORT}/inbox")
    other = f"http://127.0.0.2:{PORT}/other"
    do(app, "page", f"location.href = '{other}'", 4)
    check("a site opened after that goes to the default browser", output.count(f"OUTSIDE {other}") == 1, output[-4:])
    at = ask(app, "page", "location.host + location.pathname")
    check("and the mailbox is back, not an old sign-in page", at in (f"127.0.0.1:{PORT}/inbox", f"127.0.0.1:{PORT}/through"), at)
    do(app, "select", asks["id"], 4)
    check("location and notifications are refused", "/place-refused" in hits and "/place-given" not in hits and "/notify-granted" not in hits, [line for line in output if "PERMISSION" in line] + [k for k in hits if "notify" in k])
    stop(app)


def failing():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    broken = mailbox("/x", url=f"http://127.0.0.1:{port}/")
    app = start(mailbox("/a"), broken)
    do(app, "select", broken["id"], 0)
    check("a page that can't connect is reported", until(lambda: f"FAIL {broken['id']} offline" in output, 10), output[-3:])
    time.sleep(1)
    check("the app shows its own message", ask(app, "ui", "document.querySelector('#panel h1')?.textContent") == "The page didn’t open")
    shot("offline")
    stop(app)


def sleeping():
    a, draft, new, search = mailbox("/a"), mailbox("/draft"), mailbox("/new"), mailbox("/search")
    app = start(a, draft, new, search, MAILDOWN_MINUTE="3")
    for m in (draft, new, search):
        do(app, "select", m["id"], 3)
    check("mailboxes you switch away from go to sleep", until(lambda: slept(a) == 1), output[-4:])
    check("drafts keep mailboxes awake", slept(draft) == slept(new) == 0, output[-4:])
    # The interface has a web process of its own.
    check("sleeping ends the web process", until(lambda: len(pages()) == 3 + 1, 20), engines())
    visits = len(hits["/a"])
    do(app, "select", a["id"], 3)
    check("it wakes up signed in", len(hits["/a"]) == visits + 1 and hits["/a"][-1] == "who=a", hits["/a"][-2:])
    check("words in a search box do not keep one awake", until(lambda: slept(search) == 1, 25), output[-4:])
    do(app, "occlude", True, 0)
    check("the current one sleeps when out of sight for long", until(lambda: slept(a) == 2, 45), output[-4:])
    do(app, "occlude", False, 0)
    check("it is back when the window shows", until(lambda: len(hits["/a"]) == visits + 2, 10), len(hits["/a"]))
    stop(app)
    visits = len(hits["/a"])
    app = start(a, MAILDOWN_MINUTE="0.1")
    first = pages()
    do(app, "unused", wait=0)
    check("one left open for long is opened afresh", until(lambda: f"REFRESH {a['id']}" in output and len(hits["/a"]) >= visits + 2, 20), output[-3:])
    check("the old web process really ends", until(lambda: len(pages() & first) <= 1, 15), (first, engines()))
    stop(app)


def dialog(app):
    """The question shown before quitting."""
    found = []
    kind = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

    def each(handle, _):
        pid = ctypes.c_ulong()
        user32.GetWindowThreadProcessId(ctypes.c_void_p(handle), ctypes.byref(pid))
        name = ctypes.create_unicode_buffer(50)
        user32.GetClassNameW(ctypes.c_void_p(handle), name, 50)
        if pid.value == app.pid and name.value == "#32770" and user32.IsWindowVisible(ctypes.c_void_p(handle)):
            found.append(ctypes.c_void_p(handle))
        return True
    user32.EnumWindows(kind(each), 0)
    return found[0] if found else None


def leaving():
    IDYES, IDNO = 6, 7
    app = start(mailbox("/draft"), mailbox("/a"))
    main = window(app)
    user32.PostMessageW(main, 0x10, 0, 0)
    check("closing with a draft asks first", until(lambda: dialog(app), 8) and app.poll() is None, app.poll())
    shot("leaving")
    default = user32.SendMessageW(dialog(app), 0x400, 0, 0) & 0xFFFF
    check("the default is to stay", default == IDNO, default)
    user32.PostMessageW(dialog(app), 0x111, IDNO, 0)
    check("No keeps the app and the draft", until(lambda: not dialog(app), 5) and app.poll() is None
          and ask(app, "page", "document.querySelector('textarea').value") == "An unfinished message")
    user32.PostMessageW(main, 0x10, 0, 0)
    until(lambda: dialog(app), 8)
    user32.PostMessageW(dialog(app), 0x111, IDYES, 0)
    check("Yes quits", until(lambda: app.poll() is not None, 10), app.poll())
    stop(app)
    app = start(mailbox("/a"))
    do(app, "page", "location.href = '/slow'", 3)
    close_window(app)
    check("closing during a download asks first", until(lambda: dialog(app), 8) and app.poll() is None, (app.poll(), output[-3:]))
    stop(app)


def recovering():
    a = mailbox("/a")
    app = start(a)
    visits = len(hits["/a"])
    for pid, kind, _ in engines():
        if kind == "browser":
            subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)
    check("everything reopens if the browser engine dies", until(lambda: len(hits["/a"]) == visits + 1, 30)
          and until(lambda: ask(app, "ui", "document.querySelectorAll('#list .box').length") == 1, 15), (app.poll(), output[-4:]))
    stop(app)


def habits():
    a, b = mailbox("/a"), mailbox("/b")
    app = start(a, b)
    user32.SetForegroundWindow(window(app))
    do(app, "enter")
    keys(0x11, ord("2"))
    check("Ctrl + 2 opens the second mailbox from inside a page", config()["selected"] == b["id"], config()["selected"])
    keys(0x11, 0xDC)
    check("Ctrl + \\ folds the sidebar", config()["collapsed"])
    shot("collapsed")
    keys(0x11, 0xDC)
    threading.Timer(2, lambda: (shot("menu"), keys(0x1B))).start()
    do(app, "menu", [10, 40], 5)
    check("the menu opens and closes", ask(app, "ui", "1 + 1") == 2)
    do(app, "ui", "openForm()", 2)
    shot("add")
    do(app, "cover", False)
    folder = Path.home() / "Downloads"
    do(app, "page", "location.href = '/attachment'", 3)
    check("attachments land in Downloads", until(lambda: (folder / ATTACHMENT).exists(), 10), output[-3:])
    check("the app says so", ask(app, "ui", "document.getElementById('note').textContent") == f"Saved to Downloads: {ATTACHMENT}")
    (folder / ATTACHMENT).unlink(missing_ok=True)
    stop(app)


def updates():
    app = start(mailbox("/a"), MAILDOWN_RELEASES=BASE + "/release", MAILDOWN_MINUTE="3")
    check("a new version is found", until(lambda: config()["latest"] == "9999.1.0"), config())
    time.sleep(1)
    check("the notice opens the download page", press(app, "Version 9999.1.0 is out")
          and until(lambda: "OUTSIDE https://github.com/ningzhanglab/Maildown/releases/latest" in output, 5), output[-3:])
    stop(app)


def memory():
    """Compares one shared browser with one browser per mailbox. Not a check."""
    boxes = [mailbox(f"/m{n}") for n in range(3)]
    for folders in ("", "1"):
        app = start(*boxes, **({"MAILDOWN_FOLDERS": folders} if folders else {}))
        for n, m in enumerate(boxes, 1):
            do(app, "select", m["id"], 6)
            found = engines()
            kinds = {k: sum(kind == k for _, kind, _ in found) for k in sorted({kind for _, kind, _ in found})}
            print(f"::notice title=Memory {'folders' if folders else 'profiles'}::{n} awake: {sum(mb for *_, mb in found)} MB, {len(found)} processes {kinds}", flush=True)
        stop(app)


groups = (sign_ins, links, signing_in, failing, sleeping, leaving, recovering, habits, updates)
if "memory" in sys.argv:
    groups = (memory,)
for group in groups:
    try:
        group()
    except Exception:
        check(f"{group.__name__} ran to the end", False, traceback.format_exc())
    subprocess.run(["taskkill", "/F", "/IM", "maildown.exe"], capture_output=True)
    time.sleep(1)
print(f"{len(failures)} failed: {failures}")
sys.exit(1 if failures else 0)
