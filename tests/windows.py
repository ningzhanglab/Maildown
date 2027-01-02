#!/usr/bin/env python3
"""End-to-end check of the debug app on Windows, against a local fake mailbox.

    cargo build && python tests/windows.py            # everything
    cargo build && python tests/windows.py links      # only the named groups, one after another

Nothing here uses a real mailbox. Settings go to a temporary folder. Screenshots need Pillow and
show only the app's own windows. It presses keys and saves one small file to Downloads, so leave
the PC alone while it runs.
"""
import ctypes
import http.server
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import traceback
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "target/debug/maildown.exe"
SHOTS = ROOT / "dist/screenshots"
LOCAL = Path(tempfile.mkdtemp())
DATA = LOCAL / "Maildown"
DATA.mkdir()
SHOTS.mkdir(parents=True, exist_ok=True)
WROTE = "<script>document.querySelector('textarea').dispatchEvent(new InputEvent('input', { bubbles: true }))</script>"
# Like Outlook and Gmail, which ask to open all email links from now on.
HANDLER = "<script>navigator.registerProtocolHandler('mailto', location.origin + '/to?%s'); fetch('/WHO-handler-' + (String(navigator.registerProtocolHandler).includes('native') ? 'asked' : 'ignored'))</script>"
PAGES = {
    "/draft": "<title>Draft</title><textarea style='width:500px;height:200px'>An unfinished message</textarea>" + WROTE,
    "/blue": "<title>Blue</title><style>body{margin:0}</style><header style='background:#0f6cbd;height:48px'></header>Inbox",
    "/new": "<title>New</title><div contenteditable style='width:500px;height:300px'></div>",
    "/search": "<title>Search</title><input aria-label='Search mail' value='budget'>",
    "/done": "<title>Done</title><script>setTimeout(() => window.close(), 1500)</script>",
    "/release": '{"tag_name": "v9999.1.0"}',
    "/bridge": "<title>Bridge</title><script>fetch('/bridge-' + typeof window.ipc); try { window.chrome?.webview?.postMessage(JSON.stringify({ do: 'collapse' })) } catch {}</script>",
    "/school": "<title>School</title><p>Sign in",
    "/passing": "<title>Passing</title><script>setTimeout(() => { location = 'http://127.0.0.1:PORT/inbox' }, 500)</script>",
    "/handler": "<title>Handler</title>" + HANDLER.replace("WHO", "popup"),
    "/ask": HANDLER.replace("WHO", "page") + "<title>Ask</title><script>navigator.geolocation.getCurrentPosition(() => fetch('/place-given'), () => fetch('/place-refused')); Notification.requestPermission().then((a) => fetch('/notify-' + a))</script>",
}
hits, output, failures = {}, [], []
user32 = ctypes.windll.user32
# Real pixels, like the app, so that screenshots are cut in the right place.
user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))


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
# Only addresses of this PC itself, so that the firewall has nothing to ask.
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
PORT = server.server_port
for one in (server, http.server.ThreadingHTTPServer(("127.0.0.2", PORT), Site)):
    one.handle_error = lambda *_: None
    threading.Thread(target=one.serve_forever, daemon=True).start()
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


started = []


def start(*items, at=None, **env):
    if items:
        (DATA / "mailboxes.json").write_text(json.dumps(dict(items=items, selected=items[0]["id"], pendingDelete=[], lang="en")), encoding="utf-8")
    output.clear()
    app = subprocess.Popen([APP], env={**os.environ, "LOCALAPPDATA": str(LOCAL), **env},
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=sys.stderr, text=True, encoding="utf-8")
    started.append(app)
    threading.Thread(target=lambda: output.extend(line.strip() for line in app.stdout), daemon=True).start()
    # Before anything else covers it, if the test depends on being seen.
    if at and until(lambda: window(app), 30):
        raise_(app, at)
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


def in_front(app):
    pid = ctypes.c_ulong()
    user32.GetWindowThreadProcessId(ctypes.c_void_p(user32.GetForegroundWindow()), ctypes.byref(pid))
    return pid.value == app.pid


def keys(app, *codes):
    """Press keys together, like a person would. Never into another program."""
    if not in_front(app):
        user32.SetForegroundWindow(window(app))
        if not until(lambda: in_front(app), 3):
            raise RuntimeError("Another program is in front, so no keys were pressed. Leave the PC alone and run this again.")
    for code in codes:
        user32.keybd_event(code, 0, 0, 0)
    for code in reversed(codes):
        user32.keybd_event(code, 0, 2, 0)
    time.sleep(1.5)


def raise_(app, at):
    """Put the app in front of everything else, at this place, without giving it the keyboard."""
    NOSIZE, NOACTIVATE, TOPMOST = 1, 16, ctypes.c_void_p(-1)
    for handle in reversed(windows(app)):
        user32.SetWindowPos(handle, TOPMOST, *at, 0, 0, NOSIZE | NOACTIVATE)
    time.sleep(.5)


def pull(app, x, y, dx, dy):
    """Press the mouse at this place of the app's window, move it and let go. Returns how far each edge went."""
    def edges():
        box = (ctypes.c_long * 4)()
        user32.GetWindowRect(window(app), box)
        return list(box)
    before = edges()
    if not in_front(app):
        raise RuntimeError("Another program is in front, so the mouse was not used. Leave the PC alone and run this again.")
    user32.SetCursorPos(before[0] + x, before[1] + y)
    time.sleep(.3)
    user32.mouse_event(2, 0, 0, 0, 0)
    time.sleep(.5)
    for step in range(1, 11):
        user32.SetCursorPos(before[0] + x + dx * step // 10, before[1] + y + dy * step // 10)
        time.sleep(.03)
    user32.mouse_event(4, 0, 0, 0, 0)
    time.sleep(.7)
    return [now - then for now, then in zip(edges(), before)]


def picture(handle, width, height):
    """What one window shows, drawn by the window itself."""
    from PIL import Image
    gdi, p = ctypes.windll.gdi32, ctypes.c_void_p
    for call in (user32.GetDC, gdi.CreateCompatibleDC, gdi.CreateCompatibleBitmap, gdi.SelectObject):
        call.restype = p
    screen = p(user32.GetDC(None))
    memory = p(gdi.CreateCompatibleDC(screen))
    bitmap = p(gdi.CreateCompatibleBitmap(screen, width, height))
    before = p(gdi.SelectObject(memory, bitmap))
    user32.PrintWindow(handle, memory, 2)  # 2: with what the graphics card draws
    gdi.SelectObject(memory, before)
    header = (ctypes.c_int32 * 10)(40, width, -height, 1 | 32 << 16)
    data = ctypes.create_string_buffer(width * height * 4)
    gdi.GetDIBits(memory, bitmap, 0, height, data, header, 0)
    gdi.DeleteObject(bitmap)
    gdi.DeleteDC(memory)
    user32.ReleaseDC(None, screen)
    return Image.frombuffer("RGB", (width, height), data, "raw", "BGRX", 0, 1)


def shot(app, name):
    """A picture of the app's own windows, whatever lies over them. Nothing else of the desktop is in it."""
    try:
        from PIL import Image
        parts = []
        for handle in reversed(windows(app)):
            title, box = ctypes.create_unicode_buffer(100), (ctypes.c_long * 4)()
            user32.GetWindowTextW(handle, title, 100)
            user32.GetWindowRect(handle, box)
            if (title.value or kind_of(handle) == MENU) and box[2] - box[0] > 1:
                parts.append((box[0], box[1], picture(handle, box[2] - box[0], box[3] - box[1])))
        left, top = min(x for x, _, _ in parts), min(y for _, y, _ in parts)
        whole = Image.new("RGB", (max(x + i.width for x, _, i in parts) - left, max(y + i.height for _, y, i in parts) - top), "gray")
        for x, y, image in parts:
            whole.paste(image, (x - left, y - top))
        whole.save(SHOTS / f"{name}.png")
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


def windows(app):
    """All visible windows of the app, with its menus and questions."""
    found = []
    kind = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

    def each(handle, _):
        pid = ctypes.c_ulong()
        user32.GetWindowThreadProcessId(ctypes.c_void_p(handle), ctypes.byref(pid))
        if pid.value == app.pid and user32.IsWindowVisible(ctypes.c_void_p(handle)):
            found.append(ctypes.c_void_p(handle))
        return True
    user32.EnumWindows(kind(each), 0)
    return found


QUESTION, MENU = "#32770", "#32768"


def kind_of(handle):
    name = ctypes.create_unicode_buffer(50)
    user32.GetClassNameW(handle, name, 50)
    return name.value


def window(app):
    for handle in windows(app):
        title = ctypes.create_unicode_buffer(100)
        user32.GetWindowTextW(handle, title, 100)
        if title.value == "Maildown" and kind_of(handle) != QUESTION:
            return handle
    return None


def sign_ins():
    a, b = mailbox("/a"), mailbox("/b")
    app = start(a, b)
    do(app, "select", b["id"], 3)
    do(app, "reload", wait=2)
    check("mailboxes do not share sign-ins", hits["/b"][0] == "" and hits["/b"][-1] == "who=b", hits.get("/b"))
    check("pages are told the real browser version", "Chrome/" in hits["agent"][-1] and "Edg/" in hits["agent"][-1], hits["agent"][-1])
    check("the list is drawn", ask(app, "ui", "document.querySelectorAll('#list .box').length") == 2)
    shot(app, "sidebar")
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
    shot(app, "popup")
    stop(app)
    app = start(a)
    do(app, "page", "(window.open('/done', '', 'width=500,height=400'), 1)", 1)
    opened = until(lambda: "POPUP 127.0.0.1 — Done" in output, 5)
    check("a pop-up closes when its page asks to", opened and until(lambda: ask(app, "windows", "") == 1, 8), output[-4:])
    stop(app)


def signing_in():
    d, through, asks = mailbox("/sign-in"), mailbox("/through"), mailbox("/ask")
    app = start(d, through, asks)
    check("a school sign-in page stays in the app", ask(app, "page", "location.pathname") == "/school" and not any(line.startswith("OUTSIDE") for line in output), output)
    shot(app, "school")
    do(app, "page", "(window.open('/second-step', '', 'width=500,height=400'), 1)", 3)
    check("so does a window it opens", "POPUP localhost — Inbox" in output and "/second-step" in hits, output[-4:])
    do(app, "select", through["id"], 1)
    # A slow machine can take longer than the page itself waits.
    check("sign-in leads to the mailbox", until(lambda: ask(app, "page", "location.host + location.pathname") == f"127.0.0.1:{PORT}/inbox", 30))
    time.sleep(1)
    other = f"http://127.0.0.2:{PORT}/other"
    do(app, "page", f"location.href = '{other}'", 4)
    check("a site opened after that goes to the default browser", output.count(f"OUTSIDE {other}") == 1, output[-4:])
    at = ask(app, "page", "location.host + location.pathname")
    check("and the mailbox is back, not an old sign-in page", at in (f"127.0.0.1:{PORT}/inbox", f"127.0.0.1:{PORT}/through"), at)
    do(app, "select", asks["id"], 0)
    until(lambda: "/place-refused" in hits and any("notify" in k for k in hits), 20)
    check("location and notifications are refused", "/place-refused" in hits and "/place-given" not in hits and any("notify" in k for k in hits) and "/notify-granted" not in hits, [line for line in output if "PERMISSION" in line] + [k for k in hits if "notify" in k])
    do(app, "page", "(window.open('/handler', '', 'width=500,height=400'), 1)", 0)
    check("asking to open all email links does nothing", until(lambda: "/page-handler-ignored" in hits and "/popup-handler-ignored" in hits, 15), [k for k in hits if "handler" in k])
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
    shot(app, "offline")
    stop(app)


def sleeping():
    a, draft, new, search = mailbox("/a"), mailbox("/draft"), mailbox("/new"), mailbox("/search")
    app = start(a, draft, new, search, at=(0, 0), MAILDOWN_MINUTE="3")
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
    check("one kept awake by a draft uses less memory meanwhile", f"LOW {draft['id']}" in output, output[-4:])
    do(app, "select", draft["id"])
    check("and is back to normal, with the draft, when you return", output[::-1].index(f"NORMAL {draft['id']}") < output[::-1].index(f"LOW {draft['id']}")
          and ask(app, "page", "document.querySelector('textarea').value") == "An unfinished message", output[-4:])
    stop(app)


def away():
    a = mailbox("/a")
    app = start(a, at=(40, 40), MAILDOWN_MINUTE="1")
    visits = len(hits["/a"])
    do(app, "occlude", True, 0)
    check("the current one sleeps when out of sight for long", until(lambda: slept(a) == 1, 25), output[-4:])
    check("and uses less memory even before that", f"LOW {a['id']}" in output and output.index(f"LOW {a['id']}") < output.index(f"SLEEP {a['id']}"), output[-4:])
    do(app, "occlude", False, 0)
    check("it is back when the window shows", until(lambda: len(hits["/a"]) == visits + 1, 10), (visits, len(hits["/a"])))
    stop(app)


def refreshing():
    a = mailbox("/a")
    visits = 0
    app = start(a, at=(80, 80), MAILDOWN_MINUTE="0.1")
    first = pages()
    do(app, "unused", wait=0)
    check("one left open for long is opened afresh", until(lambda: f"REFRESH {a['id']}" in output and len(hits["/a"]) >= visits + 2, 20), output[-3:])
    check("the old web process really ends", until(lambda: len(pages() & first) <= 1, 15), (first, engines()))
    stop(app)


def dialog(app):
    """The question shown before quitting."""
    return next((handle for handle in windows(app) if kind_of(handle) == QUESTION), None)


def leaving():
    IDYES, IDNO = 6, 7
    app = start(mailbox("/draft"), mailbox("/a"))
    main = window(app)
    user32.PostMessageW(main, 0x10, 0, 0)
    check("closing with a draft asks first", until(lambda: dialog(app), 8) and app.poll() is None, app.poll())
    shot(app, "leaving")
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
    keys(app, 0x11, ord("2"))
    check("Ctrl + 2 opens the second mailbox from inside a page", config()["selected"] == b["id"], config()["selected"])
    keys(app, 0x11, 0xDC)
    check("Ctrl + \\ folds the sidebar", config()["collapsed"])
    shot(app, "collapsed")
    keys(app, 0x11, 0xDC)
    moved = pull(app, 600, 20, 60, 50)
    check("the title bar moves the window", all(abs(a - b) < 15 for a, b in zip(moved, (60, 50, 60, 50))), moved)
    check("typing still goes to the page after that", ask(app, "page", "document.hasFocus()"))
    moved = pull(app, 120, 2, 0, 40)
    check("the top edge changes its height", moved[0] == moved[2] == moved[3] == 0 and abs(moved[1] - 40) < 15, moved)
    check("and after this", ask(app, "page", "document.hasFocus()"))
    menu = lambda: any(kind_of(handle) == MENU for handle in windows(app))
    button = ask(app, "ui", "document.getElementById('menu').getBoundingClientRect().top * devicePixelRatio")
    press_menu = lambda: do(app, "ui", "document.getElementById('menu').click()", 1)
    press_menu()
    opened = until(menu, 5)
    shot(app, "menu")
    box = (ctypes.c_long * 4)()
    for handle in windows(app):
        if kind_of(handle) == MENU:
            user32.GetWindowRect(handle, box)
    menu_bottom = box[3]
    user32.GetWindowRect(window(app), box)
    check("it opens above its button", opened and box[1] < menu_bottom <= box[1] + button, (menu_bottom, box[1], button))
    keys(app, 0x1B)
    check("the menu opens and closes", opened and until(lambda: not menu(), 5) and ask(app, "ui", "1 + 1") == 2, opened)
    folded = lambda: ask(app, "ui", "document.body.classList.contains('narrow')")
    was = folded()
    press_menu()
    keys(app, ord("T"))
    check("choosing Toggle Sidebar in it works", until(lambda: folded() == (not was), 5))
    do(app, "ui", "openForm()", 2)
    shot(app, "add")
    do(app, "cover", False)
    folder = Path.home() / "Downloads"
    do(app, "page", "location.href = '/attachment'", 3)
    check("attachments land in Downloads", until(lambda: (folder / ATTACHMENT).exists(), 10), output[-3:])
    check("the app says so", ask(app, "ui", "document.getElementById('note').textContent") == f"Saved to Downloads: {ATTACHMENT}")
    (folder / ATTACHMENT).unlink(missing_ok=True)
    stop(app)


def cover(app, part=1):
    """Another program's window in front of this much of the app's width."""
    box = (ctypes.c_long * 4)()
    user32.GetWindowRect(window(app), box)
    # A little larger, because its own edges are see-through.
    size = f"{int((box[2] - box[0]) * part) + 40}x{box[3] - box[1] + 40}+{box[0] - 20}+{box[1] - 20}"
    script = ("import ctypes, tkinter as tk; ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4)); w = tk.Tk(); w.configure(bg='gray');"
              f"w.geometry('{size}'); w.attributes('-topmost', True); w.mainloop()")
    other = subprocess.Popen([sys.executable, "-c", script])
    started.append(other)
    time.sleep(2)
    return other


def covering():
    a = mailbox("/a")
    app = start(a, at=(160, 160), MAILDOWN_MINUTE="0.5")
    visits = len(hits["/a"])
    other = cover(app, .5)
    time.sleep(8)
    check("a window in front of part of it changes nothing", slept(a) == 0, output[-4:])
    other.kill()
    other = cover(app)
    check("the current one sleeps when other windows cover it", until(lambda: slept(a) == 1, 20), output[-4:])
    other.kill()
    check("it is back when they are gone", until(lambda: len(hits["/a"]) == visits + 1, 10), (visits, len(hits["/a"])))
    stop(app)


def matching():
    blue, plain = mailbox("/blue"), mailbox("/a")
    app = start(blue, plain)
    colour = lambda name="#top": ask(app, "ui", f"getComputedStyle(document.querySelector('{name}')).backgroundColor")
    side = colour("#side")
    check("the title bar has the colour of the page below", until(lambda: colour() == "rgb(15, 108, 189)", 10), colour())
    check("the sidebar keeps its own up to the top", colour("#side") == side and ask(app, "ui", "document.elementFromPoint(60, 8).closest('#side') !== null"), colour("#side"))
    shot(app, "blue")
    do(app, "select", plain["id"], 2)
    check("it follows when you switch", until(lambda: colour() == "rgb(255, 255, 255)", 10), colour())
    do(app, "select", blue["id"], .5)
    check("and when you return", until(lambda: colour() == "rgb(15, 108, 189)", 10), colour())
    do(app, "ui", "openForm()", 1)
    check("over the settings form it matches the form", until(lambda: colour() == colour("body"), 5), (colour(), colour("body")))
    stop(app)


def darkness():
    plain = mailbox("/a")
    app = start(plain, MAILDOWN_DARK="1")
    colour = lambda: ask(app, "ui", "getComputedStyle(document.querySelector('#top')).backgroundColor")
    check("the interface is dark", ask(app, "ui", "matchMedia('(prefers-color-scheme:dark)').matches"))
    check("the title bar is white over a white page all the same", until(lambda: colour() == "rgb(255, 255, 255)", 10), colour())
    stop(app)


def framing():
    a = mailbox("/a")
    app = start(a)
    gap = lambda: ask(app, "ui", "innerHeight") - ask(app, "page", "innerHeight")
    check("the page starts below the title bar", gap() == 32, gap())
    size = ask(app, "ui", "[innerWidth, innerHeight]")
    click = lambda name: ask(app, "ui", f"(document.getElementById('{name}').click(), 1)")
    click("maximize")
    check("maximizing works", until(lambda: user32.IsZoomed(window(app)), 5) and until(lambda: ask(app, "ui", "document.getElementById('top').className").endswith("full"), 5))
    check("nothing is cut off when maximized", gap() == 32, gap())
    shot(app, "maximized")
    click("maximize")
    check("and so does going back", until(lambda: not user32.IsZoomed(window(app)), 5) and until(lambda: ask(app, "ui", "[innerWidth, innerHeight]") == size, 5), size)
    click("minimize")
    check("minimizing works", until(lambda: user32.IsIconic(window(app)), 5))
    user32.ShowWindow(window(app), 9)
    for _ in range(2):
        time.sleep(1)
        click("close")
        check("the close button quits", until(lambda: app.poll() is not None, 10), app.poll())
        stop(app)
        app = start()
        now = ask(app, "ui", "[innerWidth, innerHeight]")
        check("the window comes back at the same size", all(abs(x - y) <= 1 for x, y in zip(now, size)), (size, now))
    stop(app)


def updates():
    app = start(mailbox("/a"), MAILDOWN_RELEASES=BASE + "/release", MAILDOWN_MINUTE="3")
    check("a new version is found", until(lambda: config()["latest"] == "9999.1.0"), config())
    time.sleep(1)
    check("the notice opens the download page", press(app, "Version 9999.1.0 is out")
          and until(lambda: "OUTSIDE https://github.com/ningzhanglab/Maildown/releases/latest" in output, 5), output[-3:])
    stop(app)


# These can run side by side: each has its own folder, server and app.
APART = ("sign_ins", "links failing", "signing_in updates", "sleeping", "refreshing away", "leaving recovering", "covering matching", "framing", "darkness")
# This one presses keys, so no other window may take the keyboard meanwhile.
ALONE = "habits"


def part(names):
    """Runs some groups in a process of their own. Returns what failed."""
    begun = time.time()
    run = subprocess.run([sys.executable, __file__, *names.split()], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8",
                         env={**os.environ, "PYTHONUTF8": "1"})
    print(f"---- {names} ({time.time() - begun:.0f} s)\n{run.stdout.strip()}", flush=True)
    return [names] if run.returncode else []


if len(sys.argv) > 1:
    for name in sys.argv[1:]:
        try:
            globals()[name]()
        except Exception:
            check(f"{name} ran to the end", False, traceback.format_exc())
        for one in started:
            if one.poll() is None:
                one.kill()
        time.sleep(1)
else:
    # Two at a time on GitHub's small machines, more on a bigger one.
    with ThreadPoolExecutor(max(1, min(len(APART), (os.cpu_count() or 2) // 2))) as pool:
        for failed in pool.map(part, APART):
            failures += failed
    failures += part(ALONE)
shutil.rmtree(LOCAL, ignore_errors=True)
print(f"{len(failures)} failed: {failures}")
sys.exit(1 if failures else 0)
