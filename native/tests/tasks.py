"""Windows integration check for the modeless native task manager."""
import ctypes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time

from window_fixture import user, window


class LocalPage(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"<title>Carbon test site</title><p>local page</p>")

    def log_message(self, *_):
        pass


def wait_for(condition):
    for _ in range(60):
        if condition():
            return
        time.sleep(.25)
    raise AssertionError("Task manager failed to update")


def rows(control):
    lines = []
    for i in range(user.SendMessageW(control, 0x18B, 0, 0)):  # LB_GETCOUNT
        length = user.SendMessageW(control, 0x18A, i, 0)
        text = ctypes.create_unicode_buffer(max(1024, length + 1))
        user.SendMessageW(control, 0x189, i, text)
        lines.append(text.value)
    return lines


with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder, \
        ThreadingHTTPServer(("127.0.0.1", 0), LocalPage) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    exe = str(Path(sys.argv[1]).resolve())
    data = Path(folder) / "Carbon Native"
    data.mkdir()
    (data / "settings.json").write_text("{}")
    env = {**os.environ, "LOCALAPPDATA": folder}

    def launch(page):
        subprocess.run([exe, "carbon://" + page], env=env, check=True, timeout=20)

    proc = subprocess.Popen([exe, f"http://127.0.0.1:{server.server_port}/"], env=env)
    try:
        window(proc, "Carbon test site -")
        launch("settings")
        window(proc, "Settings -")
        launch("task-manager")
        manager = window(proc, "Task manager -")
        tabs = user.GetDlgItem(manager, 101)
        processes = user.GetDlgItem(manager, 104)
        assert tabs and processes
        wait_for(lambda: any("WebView2" in line and "%" in line and "MiB" in line
                             for line in rows(processes)))
        assert any(str(proc.pid) in line for line in rows(processes))
        assert len(rows(tabs)) == 2 and "Settings" in rows(tabs)[1]
        print("PASS process counters", rows(processes), flush=True)
        user.SendMessageW(tabs, 0x186, 0, 0)
        user.SendMessageW(user.GetDlgItem(manager, 102), 0xF5, 0, 0)
        window(proc, "Carbon test site -")
        wait_for(lambda: "Active" in rows(tabs)[0])
        user.SendMessageW(tabs, 0x186, 1, 0)
        user.SendMessageW(user.GetDlgItem(manager, 103), 0xF5, 0, 0)
        wait_for(lambda: len(rows(tabs)) == 1)
        assert "Carbon test site" in rows(tabs)[0]
        user.PostMessageW(manager, 0x10, 0, 0)
        wait_for(lambda: not user.IsWindow(manager))
        window(proc, "Carbon test site -")
        print("PASS switch, close selected tab and dismiss manager")
    finally:
        if proc.poll() is None:
            proc.terminate()
        proc.wait(20)
        server.shutdown()
