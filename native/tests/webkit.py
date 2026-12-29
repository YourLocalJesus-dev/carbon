"""Check websites in WebKitGTK on Linux: python3 -B native/tests/webkit.py PROGRAM

Needs xdotool, and Xvfb or Xwayland (in a Wayland session). Runs in an X server and a profile of its own, so
that it neither takes the keyboard nor reads anybody's data. Takes about a minute."""
import http.server
import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time

PAGE = """<!doctype html><title>%(name)s</title><body style="background:%(color)s;height:3000px">
<input id=field style="font-size:40px;width:90%%"><script>
const say = (what, more) => fetch("/say", {method: "POST", body: JSON.stringify({page: "%(name)s", what, ...more})});
say("open", {agent: navigator.userAgent, cookie: document.cookie, kept: localStorage.kept ?? ""});
document.cookie = "from=%(name)s; max-age=9999"; localStorage.kept = "%(name)s";
document.onvisibilitychange = () => say("visibility", {state: document.visibilityState});
field.oninput = () => say("typed", {text: field.value, width: innerWidth, height: innerHeight});
let pictures = 0; const draw = () => { pictures++; requestAnimationFrame(draw); };
if (location.search === "?moving") { draw(); setInterval(() => say("pictures", {pictures}), 1000); }
</script>"""
said = queue.Queue()


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        name = self.path.strip("/").split("?")[0] or "home"
        body = (PAGE % {"name": name, "color": "#20a040"}).encode()
        self.send_response(404 if name == "favicon.ico" else 200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        said.put(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
        self.send_response(204)
        self.end_headers()

    def log_message(self, *_):
        pass


def x_server(number):
    if shutil.which("Xvfb"):
        return ["Xvfb", f":{number}", "-screen", "0", "1280x800x24"]
    return ["Xwayland", f":{number}", "-geometry", "1280x800"]


def wait(page, what, check=lambda _: True, seconds=8):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            event = said.get(timeout=max(0.01, end - time.monotonic()))
        except queue.Empty:
            break
        if event["page"] == page and event["what"] == what and check(event):
            return event
    raise SystemExit(f"FAIL: {page} never said {what!r}")


def tree(root):
    """The numbers of a process and all below it."""
    parents = {}
    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            fields = stat.read_text().rsplit(")", 1)[1].split()
        except OSError:
            continue
        parents.setdefault(int(fields[1]), []).append(int(stat.parent.name))
    found, waiting = [], [root]
    while waiting:
        found.append(waiting.pop())
        waiting += parents.get(found[-1], [])
    return found


def cpu(ids):
    ticks = 0
    for number in ids:
        try:
            fields = Path(f"/proc/{number}/stat").read_text().rsplit(")", 1)[1].split()
        except OSError:
            continue
        ticks += int(fields[11]) + int(fields[12])
    return ticks / os.sysconf("SC_CLK_TCK")


def private_mib(ids):
    total = 0
    for number in ids:
        try:
            lines = Path(f"/proc/{number}/smaps_rollup").read_text().splitlines()
        except OSError:
            continue
        total += sum(int(line.split()[1]) for line in lines if line.startswith("Private_Dirty"))
    return total / 1024


def named(ids, name):
    return [i for i in ids if name in Path(f"/proc/{i}/cmdline").read_text()]


def main():
    program = str(Path(sys.argv[1]).resolve())
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    site = f"http://127.0.0.1:{server.server_port}/"
    number = next(n for n in range(20, 90) if not Path(f"/tmp/.X11-unix/X{n}").exists())
    screen = subprocess.Popen(x_server(number),
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
    env = {**os.environ, "DISPLAY": f":{number}", "XDG_DATA_HOME": folder.name,
           "XDG_CONFIG_HOME": folder.name, "XDG_CACHE_HOME": folder.name}
    log = open(Path(folder.name) / "log", "w+")
    browser = None

    def press(*keys):
        subprocess.run(["xdotool", "key", "--delay", "40", *keys], env=env, check=True)

    def photo(name):
        if len(sys.argv) > 2:
            subprocess.run(["import", "-window", "root", f"{sys.argv[2]}/{name}.png"], env=env)

    def show(name):
        subprocess.run([program, site + name], env=env, check=True, timeout=20)

    try:
        while not Path(f"/tmp/.X11-unix/X{number}").exists():
            time.sleep(0.05)
        began = time.monotonic()
        browser = subprocess.Popen([program, site + "one"], env=env, stdout=log, stderr=log)
        opened = wait("one", "open")
        print(f"first page after {time.monotonic() - began:.2f} s")
        assert "AppleWebKit" in opened["agent"] and "Servo" not in opened["agent"], opened
        time.sleep(1.5)
        photo("one")

        # The page has the focus from the start, and the browser keeps its own keys.
        subprocess.run(["xdotool", "mousemove", "300", "160", "click", "1"], env=env, check=True)
        time.sleep(0.3)
        press("h", "i")
        typed = wait("one", "typed", lambda e: e["text"] == "hi")
        print("typing reaches the page, which is", typed["width"], "x", typed["height"])
        press("ctrl+r")
        wait("one", "open")
        print("Ctrl+R reloads while the page has the focus")

        # Tabs share cookies and storage, and hidden pages know that they are.
        show("two")
        opened = wait("two", "open")
        assert "from=one" in opened["cookie"] and opened["kept"] == "one", opened
        print("tabs share cookies and storage")
        time.sleep(0.5)
        press("ctrl+shift+Tab")
        wait("two", "visibility", lambda e: e["state"] == "hidden")
        press("ctrl+Tab")
        wait("two", "visibility", lambda e: e["state"] == "visible")
        print("Ctrl+Tab hides one page and shows the other")

        press("ctrl+l")
        time.sleep(0.3)
        subprocess.run(["xdotool", "type", "--delay", "20", site + "typed"], env=env, check=True)
        photo("typed")
        press("Return")
        wait("typed", "open")
        print("an address can be typed while a page is open")

        press("ctrl+f")
        time.sleep(0.5)
        photo("find")
        press("Escape")

        # One reload by itself after a crash, and none after the second.
        for expected in (True, False):
            ids = named(tree(browser.pid), "WebKitWebProcess")
            shown = max(ids)
            while not said.empty():
                said.get()
            for victim in ids:
                os.kill(victim, 9)
            if expected:
                wait("typed", "open")
                time.sleep(1)
            del shown
        time.sleep(1)
        assert browser.poll() is None, "the browser ended with its page"
        print("a crashed page reloads once, and the browser stays")
        photo("crashed")

        show("three")
        wait("three", "open")
        time.sleep(4)
        ids = tree(browser.pid)
        before = cpu(ids)
        time.sleep(5)
        print(f"idle: {(cpu(ids) - before) / 5 * 100:.1f}% of one core, "
              f"{private_mib(ids):.0f} MiB private in {len(ids)} processes, "
              f"of which {private_mib([browser.pid]):.0f} MiB the browser")
        show("four?moving")
        wait("four", "pictures")
        first = wait("four", "pictures")["pictures"]
        own = cpu([browser.pid])
        last = [wait("four", "pictures")["pictures"] for _ in range(4)][-1]
        print(f"moving page: {(last - first) / 4:.0f} pictures a second, "
              f"browser process {(cpu([browser.pid]) - own) / 4 * 100:.0f}% of one core")
        browser.terminate()
        assert browser.wait(15) == 0, "it did not end by itself"
        print("PASS")
    finally:
        if browser and browser.poll() is None:
            browser.kill()
        screen.terminate()
        log.seek(0)
        sys.stderr.write(log.read()[-3000:])


if __name__ == "__main__":
    main()
