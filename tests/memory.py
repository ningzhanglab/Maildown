#!/usr/bin/env python3
"""Compare the memory of both versions with the same sample page: python3 tests/memory.py

Needs debug builds of dist/Maildown.app and dist/Chromium/Maildown.app, and sudo for `footprint`.
The page is made up, so the figures only compare the two engines; real mail sites differ.
"""
import http.server
import json
import os
import re
import subprocess
import tempfile
import threading
import time
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# Like a large mail site: many live objects, a long list, and a few pictures.
PAGE = """<title>Mail</title><style>body{margin:0;font:14px sans-serif}.r{display:flex;gap:12px;padding:12px;border-bottom:1px solid #ddd}</style><body><script>
const store=[];for(let i=0;i<400000;i++)store.push({id:i,from:'Person '+i,subject:'Subject line number '+i,labels:['inbox','x'+i%50],read:i%3==0})
for(let i=0;i<3000;i++){const r=document.createElement('div');r.className='r';for(const t of [store[i].from,store[i].subject,'12:30']){const s=document.createElement('span');s.textContent=t;r.append(s)}document.body.append(r)}
(async()=>{for(let i=0;i<8;i++){const c=document.createElement('canvas');c.width=1600;c.height=1000;const x=c.getContext('2d');for(let k=0;k<300;k++){x.fillStyle=`hsl(${k*7%360},70%,60%)`;x.fillRect(k*53%1600,k*31%1000,200,120)}const b=await new Promise(r=>c.toBlob(r,'image/jpeg'));const m=new Image();m.src=URL.createObjectURL(b);m.style='width:800px;display:block';document.body.prepend(m);await m.decode();c.width=0}window.store=store;fetch('/ready')})()</script>"""
ready = threading.Event()


class Site(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path == "/ready":
            ready.set()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(PAGE.encode() if self.path.startswith("/mail") else b"")


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
threading.Thread(target=server.serve_forever, daemon=True).start()


def footprint(name):
    """Every process of the app, WebKit's helpers included, as Activity Monitor counts them."""
    rows = subprocess.run(["ps", "-axo", "pid=,comm="], capture_output=True, text=True).stdout.splitlines()
    total, parts = 0, []
    for row in rows:
        pid, command = row.split(None, 1)
        if f"/{name}/Maildown.app/" in command or (name == "dist" and "com.apple.WebKit." in command):
            text = subprocess.run(["sudo", "footprint", pid], capture_output=True, text=True).stdout
            found = re.search(r"Footprint: ([\d.]+) ([KMG])B", text)
            if found:
                size = float(found[1]) * {"K": 1 / 1024, "M": 1, "G": 1024}[found[2]]
                total += size
                parts.append(f"{command.split('/')[-1].replace('com.apple.WebKit.', '').replace('Maildown Helper', 'Helper')} {size:.0f}")
    return f"{total:.0f} MB ({', '.join(parts)})"


for name, folder in (("dist", "MailShelf"), ("dist/Chromium", "Maildown CEF")):
    home = Path(tempfile.mkdtemp()).resolve()
    data = home / "Library/Application Support" / folder
    data.mkdir(parents=True)
    items = [dict(id=str(uuid.uuid4()), name=f"Mail {n}", type="custom", group="Work", color="#5b7f9c", mode="inside",
                  url=f"http://127.0.0.1:{server.server_port}/mail{n}") for n in (1, 2)]
    (data / "mailboxes.json").write_text(json.dumps(dict(items=items, selected=items[0]["id"], pendingDelete=[], lang="en")))
    ready.clear()
    app = subprocess.Popen([ROOT / f"{name}/Maildown.app/Contents/MacOS/Maildown"], env={**os.environ, "HOME": str(home), "CFFIXED_USER_HOME": str(home), **({"MAILDOWN_MINUTE": "6"} if name == "dist" else {})},
                           stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, text=True)

    def do(action, arg=None):
        app.stdin.write(json.dumps({"do": action, "arg": arg}) + "\n")
        app.stdin.flush()

    def report(step):
        print(f"::notice title={name}, {step}::{footprint(name)}", flush=True)

    ready.wait(60)
    time.sleep(60)
    report("one mailbox")
    ready.clear()
    do("select", items[1]["id"])
    ready.wait(60)
    time.sleep(7)
    report("just after switching to the second")
    time.sleep(33)
    report("40 seconds after switching")
    time.sleep(50)
    report("90 seconds after switching")
    do("hide")
    time.sleep(100)
    report("window closed")
    app.kill()
    app.wait()
    subprocess.run(["pkill", "-9", "-f", f"/{name}/Maildown.app/"], check=False)
    time.sleep(15)
