"""Check ad blocking, downloads, icons and menus in WebKitGTK:
python3 -B native/tests/webkit_features.py PROGRAM [PHOTO-FOLDER]

Needs what webkit.py needs. Compiles the filter lists, so it takes about a minute."""
import http.server
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time
import zlib

import webkit
from webkit import wait
from webkit_tabs import browser

# Older versions of ImageMagick call it convert.
MAGICK = shutil.which("magick") or "convert"
asked, ever = [], set()


class Server(http.server.ThreadingHTTPServer):
    # EasyList hides nothing at 127.0.0.1.
    address_family = socket.AF_INET6


def png(size, color):
    def part(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    row = b"\0" + bytes(color) * size
    return (b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">2I5B", size, size, 8, 2, 0, 0, 0))
            + part(b"IDAT", zlib.compress(row * size)) + part(b"IEND", b""))


PAGE = """<!doctype html><title>%(name)s</title><link rel=icon href=/icon.svg type=image/svg+xml>
<link rel=icon sizes=32x32 href=/icon.png><body style="background:#20a040;margin:0;height:3000px">
<div class=ad_banner>an ad</div><div class=content>content</div>
<img src="/ads/banners/one.png"><img src="/pictures/one.png">
<a id=save href="/file" style="position:fixed;left:0;top:200px;width:100%%;height:200px">save</a><script>
const say = (what, more) => fetch("/say", {method: "POST", body: JSON.stringify({page: "%(name)s", what, ...more})});
const shows = (name) => getComputedStyle(document.querySelector(name)).display !== "none";
onload = () => setTimeout(() => say("open", {ad: shows(".ad_banner"), content: shows(".content")}), 300);
onmousedown = () => say("pressed", {});
</script>"""


class Site(webkit.Site):
    def do_GET(self):
        path = self.path.split("?")[0]
        asked.append(path)
        ever.add(path)
        kind, more, body = "text/html", {}, (PAGE % {"name": path.strip("/")}).encode()
        if path.endswith(".png"):
            kind, body = "image/png", png(32, (255, 0, 0))
        elif path in ("/file", "/slow"):
            kind, body = "application/octet-stream", b"x" * 300_000
            more = {"Content-Disposition": 'attachment; filename="report.bin"'}
        self.send_response(200)
        for name, value in {"Content-Type": kind, "Content-Length": len(body), **more}.items():
            self.send_header(name, str(value))
        self.end_headers()
        self.wfile.write(body)


def photo(env, path):
    subprocess.run(["import", "-window", "root", str(path)], env=env, check=True)


def color(path, x, y):
    text = subprocess.run([MAGICK, str(path), "-format", f"%[pixel:p{{{x},{y}}}]", "info:"],
                          capture_output=True, text=True, check=True).stdout
    return text.strip()


def seen(env, path, check, seconds=8):
    """Takes pictures until one is right. Machines without a graphics card need a while to draw."""
    end = time.monotonic() + seconds
    while True:
        photo(env, path)
        if check():
            return True
        if time.monotonic() > end:
            return False
        time.sleep(0.2)


def main():
    server = Server(("::1", 0), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    site = f"http://[::1]:{server.server_port}/"
    program = str(Path(sys.argv[1]).resolve())
    number = next(n for n in range(20, 90) if not Path(f"/tmp/.X11-unix/X{n}").exists())
    with browser(program, number, site + "first") as (process, tool, env, data):
        # A desktop may give the window of the X server another size.
        size = subprocess.run(["xdotool", "getdisplaygeometry"], env=env, capture_output=True, text=True, check=True)
        width, height = map(int, size.stdout.split())
        # Within the main menu and the list of downloads.
        in_menu = width - 90
        photos = Path(sys.argv[2]) if len(sys.argv) > 2 else data

        def go(name):
            tool("key", "ctrl+l")
            time.sleep(0.3)
            tool("type", "--delay", "15", site + name)
            asked.clear()
            tool("key", "Return")
            return wait(name, "open")

        wait("first", "open")
        tool("search", "--onlyvisible", "--name", "Carbon Native", "windowmove", "0", "0",
             "windowsize", str(width), str(height))
        started = time.monotonic()
        while len(list((data / "Filters").glob("*carbon-*"))) < 4:
            assert time.monotonic() - started < 60, "the lists were not compiled"
            time.sleep(0.2)
        time.sleep(1)
        print(f"blocking: the lists were ready after {time.monotonic() - started:.0f} s")
        page = go("blocked")
        assert not page["ad"] and page["content"], page
        assert "/ads/banners/one.png" not in asked and "/pictures/one.png" in asked, asked
        print("blocking: an ad and its request are gone, and the rest of the page is there")

        def has_icon():
            shades = [color(photos / "icon.png", x, 20) for x in range(10, 40, 4)]
            return any("255,0,0" in shade or "red" in shade for shade in shades)
        assert seen(env, photos / "icon.png", has_icon), "the tab has no icon"
        assert "/icon.png" in ever and "/icon.svg" not in ever, ever
        print("icons: the tab has the icon of the site")

        # The main menu lies over the page, which goes on showing next to it.
        tool("mousemove", str(width - 25), "56", "click", "1")
        beside = color(photos / "icon.png", 300, 160)
        assert seen(env, photos / "menu.png", lambda: color(photos / "menu.png", in_menu, 160) != beside), \
            "the menu did not open"
        assert color(photos / "menu.png", 300, 160) == beside, "the page is gone behind the menu"
        while not webkit.said.empty():
            webkit.said.get()
        tool("mousemove", "300", "600", "click", "1")
        wait("blocked", "pressed")
        assert seen(env, photos / "closed.png", lambda: color(photos / "closed.png", in_menu, 160) == beside), \
            "the menu stayed open"
        print("menus: the page stays, and a click on it closes the menu")

        tool("key", "ctrl+d")
        assert seen(env, photos / "editor.png", lambda: color(photos / "editor.png", in_menu, 160) != beside), \
            "the bookmark editor did not open"
        assert color(photos / "editor.png", 300, 160) == beside, "the page is gone behind the editor"
        tool("key", "Escape")
        time.sleep(0.5)
        print("editor: the page stays next to it")

        tool("mousemove", "300", "400", "click", "1")
        folder = Path(env["HOME"]) / "Downloads"
        is_listed = seen(env, photos / "download.png",
                         lambda: color(photos / "download.png", in_menu, 160) != beside)
        assert color(photos / "download.png", 300, 160) == beside, "the page is gone behind the question"
        time.sleep(2)
        assert not folder.exists() or not list(folder.iterdir()), "it was saved without asking"
        print("downloads: nothing is saved before the answer")

        def answer(is_wanted):
            left, top = answers[is_wanted]
            tool("mousemove", str(left), str(top), "click", "1")
        answers = {True: (width - 148, 109), False: (width - 83, 109)}
        answer(True)
        end = time.monotonic() + 8
        while not (folder / "report.bin").exists() and time.monotonic() < end:
            time.sleep(0.1)
        assert (folder / "report.bin").stat().st_size == 300_000
        assert [path.name for path in folder.iterdir()] == ["report.bin"], list(folder.iterdir())
        assert is_listed, "the list of downloads did not open"
        tool("mousemove", "300", "600", "click", "1")
        time.sleep(1.5)
        tool("mousemove", "300", "400", "click", "1")
        time.sleep(1.5)
        answer(False)
        time.sleep(1)
        assert [path.name for path in folder.iterdir()] == ["report.bin"], "it was saved after a no"
        tool("mousemove", "300", "600", "click", "1")
        time.sleep(1)
        tool("mousemove", "300", "400", "click", "1")
        time.sleep(1.5)
        answer(True)
        time.sleep(1.5)
        assert sorted(path.name for path in folder.iterdir()) == ["report (1).bin", "report.bin"]
        print("downloads: files are listed, and a second one gets a name of its own")

    settings = {"ads_allowed_on": ["[::1]"]}
    with browser(program, number + 1, site + "allowed", settings=settings) as (_, _, env, data):
        while len(list((data / "Filters").glob("*carbon-*"))) < 4:
            time.sleep(0.2)
        while not webkit.said.empty():
            webkit.said.get()
        subprocess.run(["xdotool", "key", "ctrl+r"], env=env, check=True)
        assert wait("allowed", "open")["ad"]
        print("blocking: a site that may show ads does")
    print("PASS")


if __name__ == "__main__":
    main()
