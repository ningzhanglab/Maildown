#!/usr/bin/env python3
"""End-to-end check of the debug build on Linux, against a local fake mailbox.

Needs libwebkit2gtk-4.1-dev and libxdo-dev to build, xvfb and xdotool to run:
    cargo build && xvfb-run -a -s "-screen 0 1240x800x24" python3 tests/smoke.py
The debug build reads interface commands from standard input.
"""
import ctypes
import socket
import struct
import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HOME = Path(tempfile.mkdtemp())
DATA = HOME / "maildown-data"
DATA.mkdir()
GIF = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;"
# As if you had typed in the page's first editor.
WROTE = "<script>document.querySelector('textarea,[contenteditable]').dispatchEvent(new InputEvent('input', { bubbles: true }))</script>"
PAGES = {
    "/popups": """<title>Popups</title><body style="margin:0">
        <div style="position:fixed;inset:0 0 66% 0" onclick="open('/compose', '', 'width=500,height=400')">compose</div>
        <div style="position:fixed;inset:34% 0 33% 0" onclick="open('/signed-in', '', 'width=500,height=400')">sign in</div>
        <div style="position:fixed;inset:67% 0 0 0" onclick="const w = open('about:blank'); setTimeout(() => { w.location = 'https://example.com/blank' }, 200)">link</div>""",
    "/compose": """<title>Compose</title><body style="margin:0">
        <a target="_blank" href="https://example.com/from-popup" style="position:fixed;inset:0">link</a>""",
    "/signed-in": "<title>Done</title><script>setTimeout(() => window.close(), 600)</script>",
    "/draft": "<title>Draft</title><textarea>An unfinished message</textarea>" + WROTE,
    "/search": """<title>Search</title><input type="text" aria-label="Search mail" value="budget">
        <input type="search" value="budget"><textarea style="display:none"></textarea>""",
    "/empty-message": '<title>New</title><div contenteditable style="width:500px;height:300px"></div>',
    "/minimized": '<title>Minimized</title><div style="display:none"><div contenteditable="true">Dear all</div></div>' + WROTE,
    # What a mail site may keep around by itself.
    "/untouched": """<title>Untouched</title><div style="display:none"><textarea>template</textarea><div contenteditable>signature</div>
        <input name="subjectbox" value="old"></div>""",
    "/framed": """<title>Framed</title><body style="margin:0">
        <iframe src="http://localhost:PORT/editor" style="position:fixed;inset:0;width:100%;height:100%;border:0"></iframe>""",
    "/editor": '<body style="margin:0"><textarea style="position:fixed;inset:0;width:100%;height:100%"></textarea>',
    "/two-links": """<title>Links</title><body style="margin:0">
        <a href="http://localhost:PORT/elsewhere" style="position:fixed;inset:0 0 50% 0">one</a>
        <a href="http://127.0.0.2:PORT/elsewhere" style="position:fixed;inset:50% 0 0 0">two</a>""",
    "/scrolled": "<title>Scrolled</title><script>setInterval(() => window.dispatchEvent(new WheelEvent('wheel')), 500)</script>",
    "/expired": """<title>Expired</title><script>setTimeout(() => { location = "http://localhost:PORT/school" }, 300)</script>""",
}
hits, output, failures = {}, [], []
LOG = HOME / "stderr.txt"


def crashed(kind, error, trace):
    sys.__excepthook__(kind, error, trace)
    log = LOG.read_text()[-500:] if LOG.exists() else ""
    line = f"line {trace.tb_lineno}: {error} {output[-3:]} {log}"
    if os.environ.get("GITHUB_ACTIONS"):
        print("::error title=Linux test::" + line.replace("\n", " "))


sys.excepthook = crashed


def check(name, passed, detail=""):
    print("PASS" if passed else "FAIL", name, "" if passed else detail)
    if not passed:
        failures.append(name)
        if os.environ.get("GITHUB_ACTIONS"):  # shown on the pull request, where the log is not
            print(f"::error title=Linux test::{name} {str(detail)[-700:]}".replace("\n", " "))


class Site(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        hits.setdefault(self.path, []).append(self.headers.get("Cookie") or "")
        hits.setdefault("agent", []).append(self.headers.get("User-Agent") or "")
        if self.path == "/sign-in":
            # Like a school mailbox that sends you to the school's own sign-in site first.
            self.send_response(302)
            self.send_header("Location", f"http://localhost:{server.server_port}/school")
            self.end_headers()
            return
        if self.path == "/release":
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b'{"tag_name": "v9999.1.0", "html_url": "https://example.com/not-this"}')
            return
        if self.path == "/silent" and len(hits["/silent"]) == 1:
            time.sleep(12)  # the first try gets no answer, the next one works
        self.send_response(404 if self.path == "/favicon.ico" else 200)
        if self.path == "/icon.gif":
            self.end_headers()
            self.wfile.write(GIF)
            return
        self.send_header("Content-Type", "text/html; charset=utf-8")
        if self.path in ("/a", "/b"):
            self.send_header("Set-Cookie", f"who={self.path[1]}; Max-Age=99999")
        self.end_headers()
        script = ('fetch("/bridge?" + typeof window.ipc); setTimeout(() => { location = "mailto:x@example.com" }, 300)'
                  if self.path == "/b" else "")
        if self.path in PAGES:
            self.wfile.write(PAGES[self.path].replace("PORT", str(server.server_port)).encode())
            return
        if self.path == "/stalled":
            self.wfile.write(b"<title>Stalled</title><p>Half a page" + b" " * 9000)
            self.wfile.flush()
            time.sleep(12)
            return
        link = (f'href="http://localhost:{server.server_port}/elsewhere"' if self.path == "/c"
                else 'target="_blank" href="https://example.com/x"')
        title = "Budget (2026)" if self.path == "/c" else "Inbox (3)"
        self.wfile.write(f'''<title>{title}</title><link rel="icon" href="/icon.gif"><body style="margin:0">
            <a {link} style="position:fixed;inset:0">link</a>
            <script>{script}</script>'''.encode())


server = http.server.ThreadingHTTPServer(("0.0.0.0", 0), Site)
server.handle_error = lambda *_: None  # pages closed while loading
threading.Thread(target=server.serve_forever, daemon=True).start()


def mailbox(name, group, path):
    return dict(id=str(uuid.uuid4()), name=name, type="custom", group=group, color="#5b7f9c", mode="inside",
                url=f"http://127.0.0.1:{server.server_port}{path}")


def config():
    return json.loads((DATA / "mailboxes.json").read_text())


def start(**env):
    app = subprocess.Popen([ROOT / "target/debug/maildown"], env={**os.environ, "HOME": str(HOME), **env},
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=LOG.open("a"), text=True)
    threading.Thread(target=lambda: output.extend(line.strip() for line in app.stdout), daemon=True).start()
    # It answers once it is running. Slow machines take a while the first time.
    app.stdin.write('{"do": "windows"}\n')
    app.stdin.flush()
    end = time.time() + 60
    while "JS 1" not in output and time.time() < end:
        time.sleep(.1)
    if "JS 1" in output:
        output.remove("JS 1")
    time.sleep(4)
    return app


def stop(app):
    app.terminate()
    app.wait()


def do(app, name, arg=None, wait=1.2):
    app.stdin.write(json.dumps({"do": name, "arg": arg}) + "\n")
    app.stdin.flush()
    time.sleep(wait)


def main_window():
    # Tooltips are windows with the same name, so take the largest one.
    def area(window):
        size = subprocess.run(["xdotool", "getwindowgeometry", "--shell", window], capture_output=True, text=True).stdout
        values = dict(line.split("=") for line in size.split())
        return int(values.get("WIDTH", 0)) * int(values.get("HEIGHT", 0))
    return max(subprocess.check_output(["xdotool", "search", "--name", "^Maildown$"], text=True).split(), key=area)


def click(x, y, times=1):
    subprocess.run(["xdotool", "mousemove", "--window", main_window(), str(x), str(y),
                    "click", "--repeat", str(times), "--delay", "120", "1"], check=True)
    time.sleep(1.2)


def enter(text):
    subprocess.run(["xdotool", "type", "--delay", "40", text], check=True)
    subprocess.run(["xdotool", "key", "Return"], check=True)
    time.sleep(1)


app = start()
do(app, "add", dict(name="Bad", type="custom", url="http://example.com"))
check("only https addresses can be added", config()["items"] == [])
stop(app)

a, b = mailbox("A", "学校", "/a"), mailbox("B", "学校", "/b")
(DATA / "mailboxes.json").write_text(json.dumps(dict(items=[a, b], selected=a["id"], pendingDelete=[])))
app = start()
click(600, 400)
check("external links open in the default browser", "OUTSIDE https://example.com/x" in output, output)
click(80, 125)
check("the mailbox list is drawn and clickable", config()["selected"] == b["id"])
check("mailto links leave the app", "OUTSIDE mailto:x@example.com" in output, output)
check("mail pages cannot reach the app", list(k for k in hits if "bridge" in k) == ["/bridge?undefined"])
check("mailboxes do not share sign-ins", hits["/a"] == [""] and hits["/b"] == [""])
check("pages are told the Safari version", all("Version/" in x and "Maildown/" in x for x in hits["agent"]))
check("site icons are saved", sorted(p.name for p in (DATA / "icons").iterdir()) == sorted([a["id"], b["id"]]))
click(80, 91, times=2)
enter("Lab mail")
check("double-clicking a mailbox renames it", config()["items"][0]["name"] == "Lab mail", config()["items"][0])
click(25, 64)
enter("Research")
check("clicking a group renames it for every mailbox", [m["group"] for m in config()["items"]] == ["Research", "Research"])
visits = len(hits["/a"])
do(app, "select", b["id"])
do(app, "crash", a["id"])
check("a hidden page that was shut down waits", len(hits["/a"]) == visits)
do(app, "select", a["id"], 2)
check("it reloads when shown again", len(hits["/a"]) == visits + 1, hits["/a"])
do(app, "move", dict(id=b["id"], by=-1))
check("mailboxes can be reordered", config()["items"][0]["id"] == b["id"])
do(app, "collapse")
check("the collapsed sidebar is remembered", config()["collapsed"])
click(38, 98)
do(app, "update", dict(id=b["id"], type="custom", url="https://example.com/mail", name=b["name"], group=b["group"], color=b["color"], mode="inside", badge=" 教 "))
check("a mailbox keeps the badge it was given", [m.get("badge") for m in config()["items"] if m["id"] == b["id"]] == ["教"], config())
check("the collapsed list is clickable", config()["selected"] == b["id"], config())
do(app, "add", dict(name="C", type="gmail", group="Work", mode="browser"))
check("English and Chinese default groups are the same group", config()["items"][-1]["group"] == "工作")
do(app, "remove", b["id"], 2)
check("a deleted mailbox and its icon are gone", all(m["id"] != b["id"] for m in config()["items"])
      and not (DATA / "icons" / b["id"]).exists())
do(app, "select", a["id"])
stop(app)

visits = len(hits["/a"])
app = start()
check("sign-in survives a restart", len(hits["/a"]) > visits and hits["/a"][-1] == "who=a", hits["/a"])
check("deleted sign-in data is removed on restart", not (DATA / "stores" / b["id"]).exists() and config()["pendingDelete"] == [])
stop(app)

c, d = mailbox("C", "工作", "/c"), mailbox("D", "工作", "/sign-in")
(DATA / "mailboxes.json").write_text(json.dumps(dict(items=[c, d], selected=c["id"], pendingDelete=[])))
app = start()
click(600, 400)
elsewhere = f"OUTSIDE http://localhost:{server.server_port}/elsewhere"
check("leaving the mail site opens the default browser", output.count(elsewhere) == 1, output)
click(600, 400)
check("the mailbox goes back to its own page", "/elsewhere" in hits and len(hits["/elsewhere"]) == 2, hits.get("/elsewhere"))
do(app, "select", d["id"], 2)
check("a school sign-in page stays in the app", "/school" in hits and not any("/school" in line for line in output), output)
stop(app)

def windows():
    found = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "127.0.0.1"], capture_output=True, text=True)
    return found.stdout.split()


def ask_to_close(window):
    """What clicking a window's close button does. xdotool can only destroy windows, which kills the app."""
    x = ctypes.CDLL("libX11.so.6")
    x.XOpenDisplay.restype = ctypes.c_void_p
    x.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
    x.XInternAtom.restype = ctypes.c_ulong
    x.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_long, ctypes.c_void_p]
    x.XCloseDisplay.argtypes = [ctypes.c_void_p]
    display = x.XOpenDisplay(None)
    protocols, delete = (x.XInternAtom(display, name, 0) for name in (b"WM_PROTOCOLS", b"WM_DELETE_WINDOW"))
    event = struct.pack("@iLiPLLi5l", 33, 0, 1, display, int(window), protocols, 32, delete, 0, 0, 0, 0)
    x.XSendEvent(display, int(window), 0, 0, ctypes.create_string_buffer(event, 192))
    x.XCloseDisplay(display)


def closed_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


e, f = mailbox("E", "工作", "/popups"), mailbox("F", "工作", "/a")
f["url"] = f"http://127.0.0.1:{closed_port()}/"
(DATA / "mailboxes.json").write_text(json.dumps(dict(items=[e, f], selected=e["id"], pendingDelete=[])))
app = start()
click(600, 120)
check("a pop-up shows its domain in the title", "POPUP 127.0.0.1 — Compose" in output and len(windows()) == 1, output[-4:])
for window in windows():
    subprocess.run(["xdotool", "mousemove", "--window", window, "200", "200", "click", "1"])
    time.sleep(1)
check("links in a pop-up open in the default browser", output.count("OUTSIDE https://example.com/from-popup") == 1, output[-4:])
for window in windows():
    ask_to_close(window)
    time.sleep(1)
check("a pop-up can be closed", windows() == [] and app.poll() is None, windows())
click(600, 400)
time.sleep(1.5)
check("a pop-up closes when its page asks to", "POPUP 127.0.0.1 — Done" in output and windows() == [], output[-4:])
click(600, 700)
check("a blank pop-up that leads elsewhere is handed over", "OUTSIDE https://example.com/blank" in output, output[-4:])
do(app, "select", f["id"], 2)
check("a page that can't connect is reported right away", f"FAIL {f['id']} offline" in output, output[-4:])
stop(app)

def pages(app):
    """How many web page processes the app has."""
    tree = subprocess.check_output(["ps", "-eo", "pid=,ppid=,comm="], text=True).split("\n")
    rows = [line.split(None, 2) for line in tree if line]
    family = {str(app.pid)}
    for _ in range(6):
        family |= {pid for pid, parent, _ in rows if parent in family}
    return sum(pid in family and name.startswith("WebKitWebProces") for pid, _, name in rows)


def slept(m):
    return output.count(f"SLEEP {m['id']}")


# One minute lasts one second here: mailboxes sleep as soon as you switch away,
# the current one after 10 s out of sight or 1 s with the window closed.
g, h, k = mailbox("G", "工作", "/a"), mailbox("H", "工作", "/draft"), mailbox("K", "工作", "/b")
m = mailbox("M", "工作", "/inbox")
(DATA / "mailboxes.json").write_text(json.dumps(dict(items=[g, h, k, m], selected=g["id"], pendingDelete=[])))
app = start(MAILDOWN_MINUTE="1")
do(app, "select", h["id"], 2)
do(app, "select", k["id"], 2)
do(app, "select", m["id"], 3)
check("mailboxes you switch away from go to sleep", slept(g) == slept(k) == 1, output[-4:])
check("their web processes are gone", pages(app) == 3, pages(app))
check("one with unfinished text stays awake", slept(h) == 0)
time.sleep(5)
check("the one on screen stays awake", slept(m) == 0)
visits = len(hits["/a"])
do(app, "select", g["id"], 2)
check("a sleeping mailbox wakes up signed in", len(hits["/a"]) == visits + 1 and hits["/a"][-1] == "who=a", hits["/a"][-2:])
do(app, "occlude", True, 7)
check("the current one stays awake when briefly out of sight", slept(g) == 1)
time.sleep(7)
check("it sleeps when out of sight for long", slept(g) == 2, output[-4:])
visits = len(hits["/a"])
do(app, "occlude", False, 3)
check("it is back as soon as the window shows", len(hits["/a"]) == visits + 1)
do(app, "hide", wait=5)
check("with the window closed, the current one sleeps soon", slept(g) == 3, output[-4:])
check("the interface stays while a draft is open", "UI CLOSED" not in output)
do(app, "remove", h["id"], 1)
do(app, "select", g["id"], 1)
do(app, "reveal", wait=2)
do(app, "hide", wait=6)
check("with nothing open, no web process is left", "UI CLOSED" in output and pages(app) == 0, (output[-4:], pages(app)))
visits = len(hits["/a"])
do(app, "reveal", wait=3)
check("everything is back when the window opens", len(hits["/a"]) == visits + 1 and pages(app) == 2, pages(app))
click(80, 125)
check("the list works after that", config()["selected"] == k["id"], config())
stop(app)

slept_k, slept_g = slept(k), slept(g)
rare = dict(k, rare=True)
(DATA / "mailboxes.json").write_text(json.dumps(dict(items=[g, rare, m], selected=g["id"], pendingDelete=[])))
app = start(MAILDOWN_MINUTE="3")
do(app, "select", k["id"], 2)
do(app, "select", m["id"], 4)
check("a rarely used mailbox sleeps too", slept(k) == slept_k + 1, output[-4:])
do(app, "update", dict(m, url="https://example.com/", rare=True), 1)
do(app, "select", g["id"])
click(60, 738)
check("rarely used mailboxes unfold at the bottom", config()["rareOpen"] and config()["selected"] == g["id"], config())
click(60, 738)
check("their list is clickable", config()["selected"] == m["id"], config())
do(app, "move", dict(id=m["id"], by=-1))
check("they are ordered among themselves", [x["id"] for x in config()["items"]] == [g["id"], m["id"], k["id"]], config())
check("the choice is saved", [x["rare"] for x in config()["items"]] == [False, True, True], config())
stop(app)

(DATA / "mailboxes.json").write_text(json.dumps(dict(items=[g, k, m], selected=k["id"], pendingDelete=[])))
slept_k, slept_g = slept(k), slept(g)
app = start(MAILDOWN_PRESSED="1")
do(app, "select", g["id"], 2)
time.sleep(20)
check("when memory is short, others sleep at once", (slept(k), slept(g)) == (slept_k + 1, slept_g), output[-4:])
stop(app)

app = start(MAILDOWN_PRESSED="1", MAILDOWN_MINUTE="1")
slept_g = slept(g)
do(app, "select", g["id"], 2)
do(app, "occlude", True, 5)
check("when memory is short, the current one sleeps soon after it is out of sight", slept(g) == slept_g + 1, output[-4:])
stop(app)

(DATA / "mailboxes.json").write_text(json.dumps(dict(items=[g, k, m], selected=g["id"], pendingDelete=[])))
slept_g = slept(g)
app = start(MAILDOWN_MINUTE="1")
do(app, "ui", "openForm(state.items[0])")
do(app, "hide", wait=5)
check("closing the window with the settings form open still releases the mailbox", slept(g) == slept_g + 1 and pages(app) == 1, (output[-4:], pages(app)))
visits = len(hits["/a"])
do(app, "reveal", wait=2)
do(app, "ui", "document.querySelector('form').hidden")
check("the form is still open afterwards", output[-1] == "JS false" and len(hits["/a"]) == visits, output[-3:])
do(app, "ui", "closeForm()", 3)
check("and the mailbox returns when it closes", len(hits["/a"]) == visits + 1, len(hits["/a"]) - visits)
stop(app)

def run(*items, **env):
    (DATA / "mailboxes.json").write_text(json.dumps(dict(items=items, selected=items[0]["id"], pendingDelete=[])))
    return start(**env)


# Unfinished work. All but the first are marked as rarely used, so they sleep as soon as nothing stops them.
names = ["a", "search", "empty-message", "minimized", "framed", "untouched"]
home, searched, empty, minimized, framed, untouched = (dict(mailbox(n, "工作", f"/{n}"), rare=n != "a") for n in names)
unused = dict(mailbox("unused", "工作", "/framed"), rare=True)
app = run(home, searched, empty, minimized, framed, unused, untouched)
for m in (searched, empty, minimized, unused, untouched):
    do(app, "select", m["id"], 2)
do(app, "select", framed["id"], 2)
click(600, 400)
enter("Dear all")
do(app, "select", home["id"], 22)
check("words left in a search box do not keep a mailbox awake", slept(searched) == 1)
check("an open message without text keeps it awake", slept(empty) == 0)
check("a minimized message keeps it awake", slept(minimized) == 0)
check("an editor inside another site's frame keeps it awake", slept(framed) == 0 and f'ASKED {framed["id"]} "unsure"' in output)
check("text the site keeps by itself does not", slept(untouched) == 1)
check("a frame nobody used does not", slept(unused) == 1)
stop(app)

many = [mailbox(f"Many {n}", "工作", "/a") for n in range(6)]
app = run(*many)
for m in many[1:]:
    do(app, "select", m["id"], .4)
time.sleep(3)
check("when opening many in a row, older ones sleep at once", [slept(m) for m in many] == [1, 1, 1, 1, 0, 0] and pages(app) == 3, pages(app))
time.sleep(20)
check("then only the one on screen stays awake", [slept(m) for m in many] == [1, 1, 1, 1, 1, 0] and pages(app) == 2, pages(app))
stop(app)

# An hour lasts six seconds here, and half an hour three.
long_open = mailbox("Long open", "工作", "/a")
app = run(long_open, drafted := mailbox("Drafted", "工作", "/draft"), MAILDOWN_MINUTE="0.1")
visits = len(hits["/a"])
time.sleep(5)
check("a mailbox in use is not reloaded", len(hits["/a"]) == visits)
do(app, "unused", wait=7)
check("one left open for long is opened afresh", len(hits["/a"]) == visits + 1 and output.count(f"REFRESH {long_open['id']}") == 1, output[-3:])
do(app, "unused", wait=0)
for _ in range(80):
    if output.count(f"REFRESH {long_open['id']}") == 2:
        break
    time.sleep(.1)
do(app, "cover", True, 3)
visits = len(hits["/a"])
do(app, "cover", False, 3)
check("closing the settings form brings it back", len(hits["/a"]) == visits + 1 and pages(app) == 2, (len(hits["/a"]) - visits, pages(app)))
do(app, "select", drafted["id"], 8)
do(app, "unused", wait=6)
asked = output.count(f'ASKED {drafted["id"]} "busy"')
check("but not with unfinished text", f"REFRESH {drafted['id']}" not in output, output[-3:])
stop(app)
app = run(drafted, home, MAILDOWN_MINUTE="6")
do(app, "select", home["id"], 2)
do(app, "occlude", True, 14)
checks = output.count(f'ASKED {drafted["id"]} "busy"') - asked
check("a mailbox with unfinished text is asked now and then, not all the time", 1 <= checks <= 4, checks)
stop(app)
browsing = mailbox("Browsing", "工作", "/scrolled")
app = run(browsing, MAILDOWN_MINUTE="0.1")
time.sleep(5)
do(app, "unused", wait=8)
check("nor while you scroll it from another app", f"REFRESH {browsing['id']}" not in output, output[-3:])
stop(app)

signing = mailbox("Signing in", "工作", "/sign-in")
app = run(signing, home, MAILDOWN_MINUTE="1")
do(app, "select", home["id"], 9)
check("a sign-in page waits while you fetch a code", slept(signing) == 0)
time.sleep(9)
check("a forgotten sign-in page sleeps in the end", slept(signing) == 1)
stop(app)

# Links to other sites.
links, expired = mailbox("Links", "工作", "/two-links"), mailbox("Expired", "工作", "/expired")
app = run(links, expired)
first, second = f"OUTSIDE http://localhost:{server.server_port}/elsewhere", f"OUTSIDE http://127.0.0.2:{server.server_port}/elsewhere"
before = output.count(first)
click(600, 200)
click(600, 600)
check("two links clicked in a row both leave the app", (output.count(first), output.count(second)) == (before + 1, 1), output[-4:])
time.sleep(2)
click(600, 600)
check("the same link works again", output.count(second) == 2, output[-4:])
do(app, "select", expired["id"], 5)
school = f"OUTSIDE http://localhost:{server.server_port}/school"
check("a page that keeps jumping to its sign-in site is let through", output.count(school) == 1, output[-4:])
stop(app)

# Pages that hang.
stalled, silent = mailbox("Stalled", "工作", "/stalled"), mailbox("Silent", "工作", "/silent")
app = run(stalled, silent, MAILDOWN_TIMEOUT="3")
time.sleep(1)
check("a page that stops halfway is noticed", f"FAIL {stalled['id']} slow" in output, output[-4:])
do(app, "select", silent["id"], 5)
check("a page that never answers is noticed", f"FAIL {silent['id']} slow" in output, output[-4:])
failed = len([line for line in output if line.startswith("FAIL")])
do(app, "reload", wait=5)
check("trying again works", len(hits["/silent"]) == 2 and len([x for x in output if x.startswith("FAIL")]) == failed, output[-4:])
stop(app)

# Deleting a mailbox whose own browser window is still open.
gone = mailbox("Gone", "工作", "/a")
gone["mode"] = "browser"
app = run(home, gone)
profile = DATA / "BrowserProfiles" / gone["id"]
profile.mkdir(parents=True)
browser = subprocess.Popen(["sleep", "600"])
(profile / "SingletonLock").symlink_to(f"my-mac.local-{browser.pid}")
do(app, "remove", gone["id"], 2)
check("sign-in data waits for an open browser window", profile.exists() and config()["pendingDelete"] == [gone["id"]], config())
browser.kill()
browser.wait()
time.sleep(21)
check("it is cleared once that window closes", not profile.exists() and config()["pendingDelete"] == [], config())
stop(app)

# Reordering in the settings form counts only when saved.
app = run(*(dict(m, url="https://example.com/", mode="browser", rare=False) for m in (home, searched)))
order = lambda: [m["id"] for m in config()["items"]]
for button, expected in ((866, [home["id"], searched["id"]]), (926, [searched["id"], home["id"]])):
    click(60, 774)
    click(592, 476)
    click(button, 640)
    check("Save keeps a new order" if button == 926 else "Cancel leaves the order alone", order() == expected, config())
stop(app)

# Dragging the sidebar's edge. The pointer leaves the sidebar and passes over the mail page on the way.
def drag(*xs):
    window = main_window()
    subprocess.run(["xdotool", "mousemove", "--window", window, str(xs[0]), "400", "mousedown", "1"], check=True)
    for x in xs[1:]:
        subprocess.run(["xdotool", "mousemove", "--window", window, str(x), "400"], check=True)
        time.sleep(.15)
    subprocess.run(["xdotool", "mouseup", "1"], check=True)
    time.sleep(1)


app = run(home)
drag(197, 220, 250, 277)
check("dragging the edge widens the sidebar", config()["sidebar"] == 280, config())
drag(277, 500, 700)
check("it stops at the widest", config()["sidebar"] == 320, config())
stop(app)
app = start()
drag(317, 200, 60)
check("the width is kept, and stops at the narrowest", config()["sidebar"] == 168, config())
click(165, 400, times=2)
check("double-clicking the edge resets it", config()["sidebar"] is None, config())
stop(app)

# New versions.
releases = dict(MAILDOWN_RELEASES=f"http://127.0.0.1:{server.server_port}/release", MAILDOWN_MINUTE="3")
app = run(home, **releases)
check("a new version is found", config()["latest"] == "9999.1.0", config())
click(60, 742)
check("the notice opens the download page", output[-1] == "OUTSIDE https://github.com/ningzhanglab/Maildown/releases/latest", output[-2:])
stop(app)
app = start(**releases)
time.sleep(3)
check("it asks once a day at most", len(hits["/release"]) == 1, hits["/release"])
do(app, "checkUpdates")
check("unless you ask it to", len(hits["/release"]) == 2, hits["/release"])
do(app, "autoUpdates")
stop(app)
(DATA / "mailboxes.json").write_text(json.dumps(config() | dict(checked=0)))
app = start(**releases)
time.sleep(3)
check("it never asks when that is turned off", len(hits["/release"]) == 2, hits["/release"])
stop(app)

# The settings file.
app = run(home, searched)
stop(app)
(DATA / "mailboxes.json").unlink()
(DATA / "mailboxes.json").mkdir()
app = start()
do(app, "add", dict(name="New", type="gmail", mode="browser"))
stop(app)
saved = json.loads((DATA / "mailboxes.backup.json").read_text())
check("settings that can't be read are left alone", (DATA / "mailboxes.json").is_dir() and len(saved["items"]) == 2, saved)
(DATA / "mailboxes.json").rmdir()

(DATA / "mailboxes.json").write_text("{broken")
stop(start())
check("an unreadable settings file is kept, not overwritten", any("broken" in p.name for p in DATA.iterdir()))
check("the last backup takes its place", [m["id"] for m in config()["items"]] == [home["id"], searched["id"]], config())
sys.exit(1 if failures else 0)
