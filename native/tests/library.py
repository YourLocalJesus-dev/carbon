"""Check native pages via the launcher. Optional --keys needs foreground."""
from ctypes import WINFUNCTYPE, c_void_p, c_int, windll, create_unicode_buffer, byref, c_ulong
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import os, sys, time, subprocess, threading, tempfile, uuid, sqlite3

user = windll.user32
name = "carbon-test-" + uuid.uuid4().hex + ".txt"
payload = b"Carbon download test"

class Server(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        if self.path == "/save":
            self.send_header("Content-Disposition", f'attachment; filename="{name}"')
            self.send_header("Content-Type","application/octet-stream")
            data = payload
        else:
            self.send_header("Content-Type","text/html")
            data = b'<title>Carbon fixture</title><a href="/save">save</a><script>setTimeout(()=>document.querySelector("a").click(),1500)</script>'
        self.send_header("Content-Length",str(len(data)))
        self.end_headers()
        self.wfile.write(data)

keys = "--keys" in sys.argv

def own_window():
    if keys:
        return user.GetForegroundWindow()
    found = []
    @WINFUNCTYPE(c_int, c_void_p, c_void_p)
    def check(handle, _):
        pid = c_ulong()
        user.GetWindowThreadProcessId(handle, byref(pid))
        if pid.value == process.pid and user.IsWindowVisible(handle):
            title = create_unicode_buffer(512)
            user.GetWindowTextW(handle, title, len(title))
            if "Carbon Native" in title.value:
                found.append(handle)
        return 1
    user.EnumWindows(check, 0)
    return found[0] if found else 0

def wait_for(text, seconds=35):
    end = time.monotonic()+seconds
    title = create_unicode_buffer(512)
    while time.monotonic()<end:
        window = own_window()
        pid = c_ulong()
        user.GetWindowThreadProcessId(window,byref(pid))
        user.GetWindowTextW(window,title,len(title))
        if pid.value == process.pid and text in title.value:
            print("PASS",title.value,flush=True)
            return window
        time.sleep(.2)
    raise AssertionError(f"Expected Carbon window {text}")

def ctrl(key):
    if not keys:
        address = {"H":"carbon://history", "J":"carbon://downloads"}[key]
        subprocess.run([str(Path(sys.argv[1]).resolve()),address],
                       env={**os.environ,"LOCALAPPDATA":folder},check=True,timeout=20)
        return
    wait_for("Carbon Native",3)
    for k in (17,ord(key)):
        user.keybd_event(k,0,0,0)
    time.sleep(.07)
    for k in (ord(key),17):
        user.keybd_event(k,0,2,0)

def check_page(label):
    wait_for(label + " - Carbon Native")
    time.sleep(1.4)
    assert process.poll() is None

server=ThreadingHTTPServer(("127.0.0.1",0),Server)
threading.Thread(target=server.serve_forever,daemon=True).start()
url=f"http://127.0.0.1:{server.server_port}/"
with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
    process=subprocess.Popen([str(Path(sys.argv[1]).resolve()),url],env={**os.environ,"LOCALAPPDATA":folder})
    try:
        wait_for("Carbon fixture")
        time.sleep(6)
        ctrl("H")
        check_page("History")
        db=next(Path(folder).rglob("history.sqlite3"))
        with sqlite3.connect(db) as conn:
            assert conn.execute("SELECT count(*) FROM pages WHERE url=?",(url,)).fetchone()[0]
        conn.close()
        ctrl("J")
        check_page("Downloads")
        ctrl("H")
        wait_for("History - Carbon Native")
        if keys:
            ctrl("W")
        time.sleep(1)
        assert process.poll() is None
        assert (Path.home()/"Downloads"/name).read_bytes() == payload, "Test download missing from default Downloads folder"
        print("PASS library", "shortcuts" if keys else "routes", "and recorded visit")
    finally:
        process.terminate()
        process.wait(20)
        server.shutdown()
        file=Path.home()/"Downloads"/name
        if file.is_file() and file.read_bytes()==payload:
            print("Verified test file",name)
            file.unlink()
