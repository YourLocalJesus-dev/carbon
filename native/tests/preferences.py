"""Exercise Preview 8 on Windows with temporary profiles and a loopback server."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile
import threading
import time

from window_fixture import click_row, select_tab, window

exe = str(Path(sys.argv[1]).resolve())
visits = {}


class Fixture(BaseHTTPRequestHandler):
    def do_GET(self):
        visits[self.path] = self.headers.get("User-Agent", "")
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(f"<title>Fixture {self.path}</title>".encode())

    def log_message(self, *_):
        pass


def close(proc):
    if proc.poll() is None:
        proc.terminate()
    proc.wait(20)


with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server, \
        tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}"
    env = {**os.environ, "LOCALAPPDATA": folder}
    data = Path(folder) / "Carbon Native"
    data.mkdir()
    settings = data / "settings.json"
    settings.write_text("{}")
    (data / "bookmarks.json").write_text(json.dumps({
        "version": 1, "show_bar": False, "bar": [],
        "other": [{"title": "Examples", "items": [
            {"title": "Saved page", "url": url + "/bookmark"}
        ]}]
    }))
    proc = subprocess.Popen([exe, "carbon://settings"], env=env)
    try:
        handle = window(proc, "Settings - Carbon Native")
        click_row(handle, 1)
        assert json.loads(settings.read_text()).get("prefer_servo"), "Engine toggle"
        click_row(handle, 2)
        assert json.loads(settings.read_text())["sleep_after_minutes"] == 1, "Sleep timer"
        print("PASS persisted preferences")
    finally:
        close(proc)

    proc = subprocess.Popen([exe, "carbon://bookmarks"], env=env)
    try:
        handle = window(proc, "Bookmarks - Carbon Native")
        assert "/bookmark" not in visits
        click_row(handle, 0)
        window(proc, "Fixture /bookmark")
        assert "Servo/" in visits["/bookmark"], visits
        print("PASS opening saved page with Servo", visits["/bookmark"])
    finally:
        close(proc)

    settings.write_text(json.dumps({"start_pages": [url + f"/tab{i}" for i in range(5)]}))
    proc = subprocess.Popen([exe], env=env)
    try:
        handle = window(proc, "Fixture /tab0")
        time.sleep(3)
        assert [p for p in visits if p.startswith("/tab")] == ["/tab0"], visits
        assert "Edg/" in visits["/tab0"], visits
        print("PASS default WebView2 requested only the first of five startup pages")
        select_tab(handle, 2, 5)
        window(proc, "Fixture /tab1")
        assert [p for p in visits if p.startswith("/tab")] == ["/tab0", "/tab1"], visits
        print("PASS deferred page loaded on selection")
    finally:
        close(proc)
        server.shutdown()
