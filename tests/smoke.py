#!/usr/bin/env python3
"""End-to-end check of the debug build on Linux, against a local fake mailbox.

Needs libwebkit2gtk-4.1-dev and libxdo-dev to build, xvfb and xdotool to run:
    cargo build && xvfb-run -a -s "-screen 0 1240x800x24" python3 tests/smoke.py
The debug build reads interface commands from standard input.
"""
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
hits, output, failures = {}, [], []


def check(name, passed, detail=""):
    print("PASS" if passed else "FAIL", name, "" if passed else detail)
    if not passed:
        failures.append(name)


class Site(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        hits.setdefault(self.path, []).append(self.headers.get("Cookie") or "")
        hits.setdefault("agent", []).append(self.headers.get("User-Agent") or "")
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
        self.wfile.write(f'''<title>Inbox (3)</title><link rel="icon" href="/icon.gif"><body style="margin:0">
            <a target="_blank" href="https://example.com/x" style="position:fixed;inset:0">link</a>
            <script>{script}</script>'''.encode())


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
threading.Thread(target=server.serve_forever, daemon=True).start()


def mailbox(name, group, path):
    return dict(id=str(uuid.uuid4()), name=name, type="custom", group=group, color="#5b7f9c", mode="inside",
                url=f"http://127.0.0.1:{server.server_port}{path}")


def config():
    return json.loads((DATA / "mailboxes.json").read_text())


def start():
    app = subprocess.Popen([ROOT / "target/debug/maildown"], env={**os.environ, "HOME": str(HOME)},
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    threading.Thread(target=lambda: output.extend(line.strip() for line in app.stdout), daemon=True).start()
    time.sleep(4)
    return app


def stop(app):
    app.terminate()
    app.wait()


def do(app, name, arg=None, wait=1.2):
    app.stdin.write(json.dumps({"do": name, "arg": arg}) + "\n")
    app.stdin.flush()
    time.sleep(wait)


def click(x, y):
    window = subprocess.check_output(["xdotool", "search", "--name", "^Maildown$"], text=True).split()[-1]
    subprocess.run(["xdotool", "mousemove", "--window", window, str(x), str(y), "click", "1"], check=True)
    time.sleep(1.2)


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
do(app, "move", dict(id=b["id"], by=-1))
check("mailboxes can be reordered", config()["items"][0]["id"] == b["id"])
do(app, "collapse")
check("the collapsed sidebar is remembered", config()["collapsed"])
click(38, 75)
check("the collapsed list is clickable", config()["selected"] == b["id"])
do(app, "add", dict(name="C", type="gmail", group="School", mode="browser"))
check("English and Chinese default groups are the same group", config()["items"][-1]["group"] == "学校")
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

(DATA / "mailboxes.json").write_text("{broken")
stop(start())
check("an unreadable settings file is kept, not overwritten", any("broken" in p.name for p in DATA.iterdir()))
sys.exit(1 if failures else 0)
