"""Measure resting tabs in WebView2 on Windows, and check that nothing is lost:
python -B native/tests/webview_memory.py PROGRAM [--measure] [--defaults]

Opens small pages of its own in a new profile, and presses keys in the window that is in front, so
leave the computer alone meanwhile. With --measure it only prints numbers, for older builds."""
import ctypes
import http.server
import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import tempfile
import threading
import time

PLAIN = 6
PAGE = """<!doctype html><title>%(name)s</title><body style="height:5000px"><h1>%(name)s</h1><input id=field><script>
// Like the data and pictures of an ordinary page.
const data = Array.from({length: 40}, (_, n) => new Float64Array(1 << 16).fill(n + 0.5));
const say = (what) => fetch("/say", {method: "POST", body: JSON.stringify(
    {page: "%(name)s", what, y: scrollY, text: field.value, state: document.visibilityState})});
const mark = Math.random();
document.addEventListener("visibilitychange", () => say("visibility"));
addEventListener("scroll", () => say("scroll"));
onload = () => {
    if ("%(name)s" === "draft") field.value = "unsent";
    if ("%(name)s" === "stored") sessionStorage.step = "2";
    say("open");
    if (location.search === "?first") { history.replaceState(null, "", location.pathname); scrollTo(0, 700); }
};
</script>"""
said = queue.Queue()


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = (PAGE % {"name": self.path.split("?")[0].strip("/")}).encode()
        self.send_response(200)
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


def wait(page, what, check=lambda _: True, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            event = said.get(timeout=max(0.01, end - time.monotonic()))
        except queue.Empty:
            break
        if event["page"] == page and event["what"] == what and check(event):
            return event
    raise AssertionError(f"{page} never said {what!r}")


def memory(main):
    """Of Carbon and its web views in MiB: the private working set, which is what is in memory right
    now, and all that they have reserved for themselves, some of which Windows may have moved to the
    disk. Then how many processes they are."""
    script = f"""
        $rows = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "Name LIKE 'carbon-native%' OR Name LIKE 'msedgewebview2%'")
        $ids = @({main})
        do {{
          $new = @($rows | Where-Object {{ $_.CreatingProcessID -in $ids -and $_.IDProcess -notin $ids }} | Select-Object -ExpandProperty IDProcess)
          $ids += $new
        }} while ($new.Count)
        $group = @($rows | Where-Object {{ $_.IDProcess -in $ids }})
        "$(($group | Measure-Object WorkingSetPrivate -Sum).Sum/1MB) $(($group | Measure-Object PrivateBytes -Sum).Sum/1MB) $($group.Count)"
    """
    answer = subprocess.run(["powershell", "-NoProfile", "-Command", script], capture_output=True,
                            text=True, check=True).stdout.split()
    in_memory, reserved = (float(number.replace(",", ".")) for number in answer[:2])
    return in_memory, reserved, int(answer[2])


def press(number):
    """Ctrl and a digit, which chooses a tab."""
    keys = (0x11, 0x30 + number)
    for key in keys:
        ctypes.windll.user32.keybd_event(key, 0, 0, 0)
    for key in reversed(keys):
        ctypes.windll.user32.keybd_event(key, 0, 2, 0)


def main():
    program, only_measure = str(Path(sys.argv[1]).resolve()), "--measure" in sys.argv
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    names = [f"plain{n}" for n in range(1, PLAIN + 1)] + ["draft", "stored", "shown"]
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        data = Path(folder) / "Carbon Native"
        data.mkdir()
        # Instead of five minutes. Long enough to measure before.
        defaults = "--defaults" in sys.argv
        if not defaults:
            (data / "settings.json").write_text(json.dumps({"sleep_after_minutes": 0.5}))
        env = {**os.environ, "LOCALAPPDATA": folder}
        process = None
        try:
            for index, name in enumerate(names):
                # Sites of their own, which get processes of their own.
                address = f"http://{name}.localhost:{server.server_port}/{name}?first"
                command = [program, address]
                if index:
                    subprocess.run(command, env=env, timeout=30, check=True)
                else:
                    process = subprocess.Popen(command, env=env)
                wait(name, "open")
            time.sleep(4)
            before = memory(process.pid)
            time.sleep(70 if defaults else 45)
            after = memory(process.pid)
            for when, (in_memory, reserved, processes) in ("open", before), ("resting", after):
                print(f"{len(names)} tabs, {when}: {in_memory:.0f} MiB in memory, {reserved:.0f} MiB "
                      f"reserved, {processes} processes", flush=True)
            if only_measure:
                return
            assert after[2] <= before[2] - PLAIN + 1, "resting tabs still have their processes"
            press(1)
            wait("plain1", "open")
            wait("plain1", "scroll", lambda event: event["y"] == 700)
            print("a tab that was closed comes back to where it was", flush=True)
            for number, name, text in (7, "draft", "unsent"), (8, "stored", ""):
                press(number)
                event = wait(name, "visibility", lambda event: event["state"] == "visible")
                assert event["text"] == text and event["y"] == 700, event
            print("tabs that would lose something were kept", flush=True)
            assert process.poll() is None
            print("PASS")
        finally:
            if process:
                process.terminate()
                process.wait(20)


if __name__ == "__main__":
    main()
