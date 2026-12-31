"""Measure resting tabs in WebView2 on Windows, and check that nothing is lost:
python -B native/tests/webview_memory.py PROGRAM [--measure] [--defaults]

Opens local pages in a new profile. The optional --measure flag skips the restore checks.
Leave the test window at its default layout."""
from window_fixture import select_tab, window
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
    {page: "%(name)s", what, y: scrollY, text: field.value, state: document.visibilityState,
     mark, stored: "%(name)s" === "stored" ? sessionStorage.step : null})});
const mark = Math.random();
document.addEventListener("visibilitychange", () => say("visibility"));
addEventListener("scroll", () => say("scroll"));
onload = () => {
    if ("%(name)s" === "draft") field.value = "unsent";
    if ("%(name)s" === "stored") sessionStorage.step = "2";
    say("open");
    setTimeout(() => say("settled"), 1200);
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
    last = None
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            event = said.get(timeout=max(0.01, end - time.monotonic()))
        except queue.Empty:
            break
        if event["page"] == page:
            last = event
        if event["page"] == page and event["what"] == what and check(event):
            return event
    raise AssertionError(f"{page} never said {what!r}, last report {last}")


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


def idle_cpu(pid):
    """Measure CPU seconds for the same processes over a quiet 12-second interval."""
    script = f"""
        $rows = Get-CimInstance Win32_Process -Filter "Name='carbon-native.exe' OR Name='msedgewebview2.exe'"
        $ids = @({pid})
        do {{
            $new = @($rows | Where-Object {{ $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids }} | Select-Object -ExpandProperty ProcessId)
            $ids += $new
        }} while ($new.Count)
        $procs = @(Get-Process -Id $ids -ErrorAction Stop)
        $before = ($procs | Measure-Object CPU -Sum).Sum
        $parent = (Get-Process -Id {pid}).CPU
        $watch = [Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Seconds 12
        $after = (Get-Process -Id $ids -ErrorAction Stop | Measure-Object CPU -Sum).Sum
        $factor = 100 / $watch.Elapsed.TotalSeconds
        ($after - $before) * $factor
        ((Get-Process -Id {pid}).CPU - $parent) * $factor
    """
    value = subprocess.check_output(["powershell", "-NoProfile", "-Command", script], text=True)
    total, parent = map(float, value.replace(",", ".").split())
    print(f"Idle CPU (12 s): {total:.2f}% of one core ({parent:.2f}% in the main process)", flush=True)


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
            marks = {}
            for index, name in enumerate(names):
                # Sites of their own, which get processes of their own.
                address = f"http://{name}.localhost:{server.server_port}/{name}?first"
                command = [program, address]
                if index:
                    subprocess.run(command, env=env, timeout=30, check=True)
                else:
                    process = subprocess.Popen(command, env=env)
                marks[name] = wait(name, "open")["mark"]
            time.sleep(4)
            before = memory(process.pid)
            time.sleep(70 if defaults else 45)
            after = memory(process.pid)
            for when, (in_memory, reserved, processes) in ("open", before), ("resting", after):
                print(f"{len(names)} tabs, {when}: {in_memory:.0f} MiB in memory, {reserved:.0f} MiB "
                      f"reserved, {processes} processes", flush=True)
            idle_cpu(process.pid)
            if only_measure:
                return
            assert after[2] <= before[2] - PLAIN + 1, "resting tabs still have their processes"
            handle = window(process, "shown - Carbon Native")
            select_tab(handle, 1, len(names))
            assert wait("plain1", "open")["mark"] != marks["plain1"]
            # At fractional display scales, scroll positions can land between CSS pixels.
            event = wait("plain1", "settled")
            assert abs(event["y"] - 700) <= 1, event
            print("a tab that was closed comes back to where it was", flush=True)
            for number, name, text in (7, "draft", "unsent"), (8, "stored", ""):
                select_tab(handle, number, len(names))
                event = wait(name, "visibility", lambda event: event["state"] == "visible")
                assert event["mark"] == marks[name], event
                assert event["text"] == text and abs(event["y"] - 700) <= 1, event
                if name == "stored":
                    assert event["stored"] == "2", event
            print("tabs that would lose something were kept", flush=True)
            assert process.poll() is None
            print("PASS")
        finally:
            if process:
                process.terminate()
                process.wait(20)


if __name__ == "__main__":
    main()
