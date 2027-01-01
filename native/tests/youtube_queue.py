"""Compare queueing three YouTube watch links in Automatic and explicit timer modes.
python -B native/tests/youtube_queue.py PROGRAM [--eager] [--baseline]
--baseline supports older builds that have no task manager and load every link.
"""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time

from window_fixture import rows, select_tab, user, wait_for, window
from youtube_perf import CLIP, measure


def run(exe, folder, server):
    data = Path(folder) / "Carbon Native"
    data.mkdir()
    eager = "--eager" in sys.argv
    settings = {"sleep_after_minutes": 5} if eager else {}
    (data / "settings.json").write_text(json.dumps(settings))
    (data / "bookmarks.json").write_text(json.dumps({
        "version": 1, "show_bar": True, "other": [],
        "bar": [{"title": "Video bookmark", "url": CLIP}]
    }))
    env = {**os.environ, "LOCALAPPDATA": folder, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": "--mute-audio"}
    proc = subprocess.Popen([exe, f"http://127.0.0.1:{server.server_port}/"], env=env)
    try:
        handle = window(proc, "Queue test -")
        scale = user.GetDpiForWindow(handle) / 96
        point = (round(91 * scale) << 16) | round(42 * scale)
        for _ in range(3):
            # Middle-click the first bookmark in the disposable profile only.
            for message, buttons in [(0x200, 0), (0x207, 16), (0x208, 0)]:
                assert user.PostMessageW(handle, message, buttons, point)
                time.sleep(.2)
            time.sleep(.5)
        time.sleep(12)
        measure(proc.pid, "Three background links")
        if "--baseline" not in sys.argv:
            subprocess.run([exe, "carbon://task-manager"], env=env, check=True, timeout=20)
            manager = window(proc, "Task manager -")
            tabs = user.GetDlgItem(manager, 101)
            wait_for(lambda: len(rows(tabs)) == 4)
            listing = rows(tabs)
            print(listing, flush=True)
            assert "Active" in listing[0]
            assert all(("WebView2" if eager else "Unloaded") in line for line in listing[1:])
            user.PostMessageW(manager, 0x10, 0, 0)
            wait_for(lambda: not user.IsWindow(manager))
        select_tab(handle, 2, 4)
        window(proc, "Me at the zoo")
        print("PASS selected video opens")
    finally:
        proc.terminate()
        proc.wait(15)


class LocalPage(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"<title>Queue test</title>")

    def log_message(self, *_):
        pass


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder, \
            ThreadingHTTPServer(("127.0.0.1", 0), LocalPage) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            run(str(Path(sys.argv[1]).resolve()), folder, server)
        finally:
            server.shutdown()
