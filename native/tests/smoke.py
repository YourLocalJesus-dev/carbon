"""Try a finished build on Windows, macOS or Linux: python3 -B native/tests/smoke.py PROGRAM [REPORT-FOLDER]

Opens local pages in the system's web view with a profile of its own. Needs a desktop, or Xvfb on
Linux, but no keyboard and nothing from the internet. Takes about a minute."""
import http.server
import json
import os
from pathlib import Path
import queue
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zlib

PAGE = """<!doctype html><title>%(name)s page</title><link rel=icon href=/icon.png>
<body style="background:#20a040;height:3000px"><h1>%(name)s</h1>
<div class=ad_banner>an ad</div><div class=content>content</div>
<img src="/ads/banners/%(name)s.png"><img src="/pictures/one.png"><a id=save href=/file>save</a><script>
const shows = (name) => getComputedStyle(document.querySelector(name)).display !== "none";
onload = () => setTimeout(() => {
    fetch("/say", {method: "POST", body: JSON.stringify({
        page: "%(name)s", agent: navigator.userAgent, kept: localStorage.from ?? "",
        ad: shows(".ad_banner"), content: shows(".content")})});
    localStorage.from = "%(name)s";
    if (location.search === "?save") save.click();
}, 500);
</script>"""
MAC, WINDOWS = sys.platform == "darwin", os.name == "nt"
said, asked = queue.Queue(), []


class Server(http.server.ThreadingHTTPServer):
    # EasyList hides nothing at 127.0.0.1.
    address_family = socket.AF_INET6


def png():
    def part(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return (b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">2I5B", 32, 32, 8, 2, 0, 0, 0))
            + part(b"IDAT", zlib.compress((b"\0" + b"\xff\0\0" * 32) * 32)) + part(b"IEND", b""))


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path = self.path.split("?")[0]
        asked.append(path)
        kind, more, body = "text/html", {}, (PAGE % {"name": path.strip("/")}).encode()
        if path.endswith(".png"):
            kind, body = "image/png", png()
        elif path == "/file":
            kind, body = "application/octet-stream", b"x" * 300_000
            more = {"Content-Disposition": 'attachment; filename="report.bin"'}
        self.send_response(200)
        for name, value in {"Content-Type": kind, "Content-Length": len(body), **more}.items():
            self.send_header(name, str(value))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        said.put(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
        self.send_response(204)
        self.end_headers()

    def log_message(self, *_):
        pass


def until(what, check, seconds=60):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if check():
            return
        time.sleep(0.2)
    raise AssertionError(f"{what} did not happen in {seconds} seconds")


def photo(path):
    if MAC:
        subprocess.run(["screencapture", "-x", str(path)], check=False)
    elif WINDOWS:
        script = ("Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
                  "$s=[Windows.Forms.Screen]::PrimaryScreen.Bounds;"
                  "$b=New-Object Drawing.Bitmap $s.Width,$s.Height;"
                  "[Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location,[Drawing.Point]::Empty,$s.Size);"
                  f"$b.Save('{path}')")
        subprocess.run(["powershell", "-NoProfile", "-Command", script], check=False)
    else:
        subprocess.run(["import", "-window", "root", str(path)], check=False)


def main():
    program = str(Path(sys.argv[1]).resolve())
    report = Path(sys.argv[2] if len(sys.argv) > 2 else tempfile.mkdtemp()).resolve()
    report.mkdir(parents=True, exist_ok=True)
    server = Server(("::1", 0), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    site = f"http://[::1]:{server.server_port}/"
    # macOS has a long name for its own, too long for the socket that takes addresses.
    with tempfile.TemporaryDirectory(dir="/tmp" if MAC else None, ignore_cleanup_errors=True) as folder:
        env = {**os.environ, "HOME": folder, "XDG_DATA_HOME": folder, "XDG_CONFIG_HOME": folder,
               "XDG_CACHE_HOME": folder, "LOCALAPPDATA": folder}
        with open(report / "browser.log", "wb") as log:
            process = subprocess.Popen([program, site + "first"], env=env, stdout=log, stderr=log)
            try:
                check(process, program, site, env, Path(folder), report)
            finally:
                photo(report / "last.png")
                process.terminate()
                try:
                    process.wait(20)
                except subprocess.TimeoutExpired:
                    process.kill()


def check(process, program, site, env, folder, report):
    def page(name, search=""):
        """Opens an address as other programs do, which adds a tab."""
        if name != "first":
            subprocess.run([program, site + name + search], env=env, timeout=30, check=True)
        while True:
            event = said.get(timeout=60)
            if event["page"] == name:
                return event

    first = page("first")
    assert "Servo" not in first["agent"], first
    assert ("Edg/" if WINDOWS else "AppleWebKit") in first["agent"], first
    print("a website opens in the system's web view:", first["agent"], flush=True)
    until("asking for the icon", lambda: "/icon.png" in asked)
    print("the site's icon is fetched", flush=True)
    time.sleep(1)
    photo(report / "first.png")
    second = page("second")
    assert second["kept"] == "first", second
    print("tabs share what sites store", flush=True)
    if WINDOWS:
        assert process.poll() is None
        print("PASS")
        return

    # The lists are compiled the first time, for which pages do not wait.
    started = time.monotonic()
    number = 0
    while True:
        number += 1
        blocked = page(f"try{number}")
        if not blocked["ad"]:
            break
        assert time.monotonic() - started < 150, "ads are not blocked"
        time.sleep(4)
    page("blocked")
    assert blocked["content"] and "/ads/banners/blocked.png" not in asked and "/pictures/one.png" in asked
    print(f"ads are blocked, {time.monotonic() - started:.0f} s after the first page", flush=True)
    photo(report / "blocked.png")
    page("saving", "?save")
    until("the download", lambda: list(folder.rglob("report.bin")), 30)
    time.sleep(1)
    photo(report / "download.png")
    files = list(folder.rglob("report*"))
    assert len(files) == 1 and files[0].stat().st_size == 300_000, files
    print("a download arrives whole", flush=True)
    assert process.poll() is None, "the browser has stopped"
    print("PASS")


if __name__ == "__main__":
    main()
