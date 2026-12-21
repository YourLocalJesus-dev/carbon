"""Windows Carbon benchmark. Run after loading tools/desktop-env.ps1."""
import argparse
import ctypes as c
from ctypes import wintypes as wt
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
from contextlib import ExitStack, contextmanager

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / ".local/bench-tools"))
import psutil

APPS = {"compat": "compatibility/target/release/carbon-compat.exe",
        "servo": "desktop/target/debug/carbon.exe"}
user = c.windll.user32
user.GetDlgItem.restype = wt.HWND
user.GetDlgItem.argtypes = (wt.HWND, c.c_int)
user.PostMessageW.argtypes = (wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
user.GetWindowThreadProcessId.argtypes = (wt.HWND, c.POINTER(wt.DWORD))
user.IsWindowVisible.argtypes = (wt.HWND,)


class GuiInfo(c.Structure):
    _fields_ = [('size', wt.DWORD), ('flags', wt.DWORD), ('active', wt.HWND),
                ('focus', wt.HWND), ('other', wt.HWND * 4), ('caret', wt.RECT)]


def verify_focus(hwnd, code):
    info = GuiInfo()
    info.size = c.sizeof(info)
    tid = user.GetWindowThreadProcessId(hwnd, None)
    for _ in range(50):
        if user.GetGUIThreadInfo(tid, c.byref(info)) and info.focus and info.focus == user.GetDlgItem(hwnd, code):
            return
        time.sleep(.1)
    raise RuntimeError(f'Keyboard focus did not reach control {code}, focused {user.GetDlgCtrlID(wt.HWND(info.focus))}')


def window(pid, dialog=False):
    found = []
    @c.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def visit(hwnd, _):
        owner = wt.DWORD()
        user.GetWindowThreadProcessId(hwnd, c.byref(owner))
        if owner.value == pid and user.IsWindowVisible(hwnd):
            if dialog:
                name = c.create_unicode_buffer(128)
                user.GetWindowTextW(wt.HWND(hwnd), name, len(name))
                if name.value == 'Carbon — Unload background tabs':
                    found.append(hwnd)
            elif user.GetDlgItem(hwnd, 11):
                found.append(hwnd)
        return True
    user.EnumWindows(visit, 0)
    return found[0] if found else None


def command(hwnd, code):
    if not user.PostMessageW(hwnd, 0x111, code, user.GetDlgItem(hwnd, 11)):
        raise RuntimeError(f'Command {code} failed')


def unload(proc, hwnd, server, rows, seconds):
    command(hwnd, 10)  # Close the animation, returning to ten reading tabs.
    time.sleep(2)
    command(hwnd, 35)
    for _ in range(100):
        dialog = window(proc.pid, dialog=True)
        if dialog:
            break
        time.sleep(.1)
    else:
        raise RuntimeError('Missing unload confirmation')
    # Only the test process and exact dialog title above are eligible.
    user.PostMessageW(dialog, 0x111, 6, user.GetDlgItem(dialog, 6))
    time.sleep(8)  # Give renderer processes time to exit.
    rows.append(measure(proc, '10 after unload', seconds))
    server.ready.discard(1)
    command(hwnd, 11)
    for _ in range(100):
        if 1 in server.ready:
            print('First tab reloaded', flush=True)
            return
        time.sleep(.1)
    raise RuntimeError('Deferred tab failed to reload')


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path.startswith('/intervals/'):
            # Half-second batches of animation callback intervals from our local page.
            times = [float(v) for v in self.path[11:].split(',')]
            self.server.intervals.extend(times)
            self.send_response(204)
            self.end_headers()
            return
        if self.path.startswith('/ready/'):
            self.server.ready.add(int(self.path.split('/')[-1]))
            self.send_response(204)
            self.end_headers()
            return
        if not self.path[1:].isdigit():
            self.send_error(404)
            return
        index = int(self.path[1:])
        body = f"""<!doctype html><title>Page {index}</title>
        <style>body{{font:17px system-ui;margin:5%}} article{{padding:5px}}</style>
        <h1>Local reading test {index}</h1><input aria-label="Notes">
        <output></output>""" + ''.join(
            f'<article><b>Item {i}</b> Local page text for testing layout and scrolling.</article>'
            for i in range(300))
        if index == 11:
            body += """<script>let frames=0,last=0,batch=[],sent=0;
              function frame(now){
                if(last)batch.push((now-last).toFixed(2))
                last=now
                if(now-sent>500 && batch.length){
                  fetch('/intervals/'+batch.join(','))
                  sent=now;batch=[]
                }
                document.querySelector('output').textContent=++frames
                requestAnimationFrame(frame)
              }requestAnimationFrame(frame)</script>"""
        data = (body + f"<script>fetch('/ready/{index}')</script>").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def sample(root):
    cpu, rss, private = {}, 0, 0
    for proc in [root, *root.children(recursive=True)]:
        try:
            info = proc.memory_info()
            t = proc.cpu_times()
            cpu[proc.pid, proc.create_time()] = t.user + t.system
            rss += info.rss
            private += info.private
        except psutil.NoSuchProcess:
            continue
    return cpu, rss / 1048576, private / 1048576


def measure(root, name, seconds, server=None):
    time.sleep(2)
    previous, _, _ = sample(root)
    if server is not None:
        server.intervals.clear()
    start = time.monotonic()
    ram, commit, used = [], [], 0
    while time.monotonic() - start < seconds:
        time.sleep(0.5)
        current, rss, private = sample(root)
        used += sum(max(0, t - previous.get(key, t)) for key, t in current.items())
        previous = current
        ram.append(rss)
        commit.append(private)
    elapsed = time.monotonic() - start
    row = dict(stage=name, processes=len(previous), seconds=round(elapsed, 2),
               rss_mib=round(statistics.mean(ram), 1), private_mib=round(statistics.mean(commit), 1),
               cpu_pct=round(100 * used / elapsed / psutil.cpu_count(), 3))
    row['cpu_seconds'] = round(used, 3)
    if server is not None:
        samples = list(server.intervals)
        if len(samples) < 10:
            raise RuntimeError('Too few animation callbacks recorded')
        row.update(callbacks=len(samples), median_ms=statistics.median(samples),
                   p95_ms=round(statistics.quantiles(samples, n=20)[-1], 2))
    print(row, flush=True)
    return row


@contextmanager
def temporary_profile(base):
    # WebView2 can hold files briefly after Carbon's window closes.
    folder = tempfile.TemporaryDirectory(dir=base, prefix="profile-bench-")
    try:
        yield Path(folder.name)
    finally:
        for attempt in range(121):
            try:
                folder.cleanup()
                break
            except PermissionError:
                if attempt == 120:
                    raise
                time.sleep(.5)


def run(engine, seconds, server, profile):
    server.intervals = []
    server.ready = set()
    paths = [f'0 http://127.0.0.1:{server.server_port}/{n}\n' for n in range(1, 12)]
    (profile / 'session.txt').write_text('Carbon1 closed 0 11\n' + ''.join(paths), encoding='ascii')
    env = dict(os.environ, CARBON_PROFILE=profile.name.removeprefix('profile-'))
    start = time.monotonic()
    program = ROOT / APPS[engine]
    proc = subprocess.Popen([program], env=env, cwd=program.parent)
    root = psutil.Process(proc.pid)
    hwnd = None
    rows = []
    try:
        for n in range(1, 12):
            if n > 1:
                command(hwnd, 11)
            deadline = time.monotonic() + 30
            while n not in server.ready or not hwnd:
                hwnd = window(proc.pid)
                if proc.poll() is not None or time.monotonic() > deadline:
                    raise RuntimeError(f'{engine} failed at page {n}: {server.ready}')
                time.sleep(.05)
            if n == 1:
                startup = round(time.monotonic() - start, 2)
                print(engine, 'first page seconds', startup, flush=True)
            if args.accessibility_only:
                break
            if n in (1, 5, 10, 11):
                rows.append(measure(root, str(n) if n < 11 else '10+animation', seconds, server if n == 11 else None))
                if server.ready != set(range(1, n+1)):
                    raise RuntimeError(f'Unexpected page loads: {server.ready}')
        if not args.skip_unload and not args.accessibility_only:
            unload(root, hwnd, server, rows, seconds)
        if args.accessibility_only:
            time.sleep(2)
            command(hwnd, 21)  # Show Find
            verify_focus(hwnd, 22)
            from comtypes.client import CreateObject, GetModule
            uia = GetModule("UIAutomationCore.dll")
            client = CreateObject(uia.CUIAutomation, interface=uia.IUIAutomation)
            for code, expected, role in [(12, "Address", 50004), (22, "Find", 50004),
                                          (5, "Go", 50000), (25, "Done", 50000)]:
                node = client.ElementFromHandle(user.GetDlgItem(hwnd, code))
                print(code, node.CurrentName, node.CurrentControlType, node.CurrentIsKeyboardFocusable, flush=True)
                if (node.CurrentName != expected or node.CurrentControlType != role
                        or not node.CurrentIsKeyboardFocusable):
                    raise RuntimeError("Missing Windows accessibility name or role: " + expected)
            command(hwnd, 12)
            verify_focus(hwnd, 12)
            for _ in range(100):
                if not any(user.GetAsyncKeyState(key) & 0x8000 for key in (16, 17, 18)):
                    break
                time.sleep(.05)
            user.PostMessageW(user.GetDlgItem(hwnd, 12), 0x100, 9, 1)  # Tab
            verify_focus(hwnd, 5)
            print("Tab moved focus from Address to Go", flush=True)
            if user.GetDlgItem(hwnd, 58):
                raise RuntimeError("Dock allocated before first use")
            command(hwnd, 50)
            verify_focus(hwnd, 58)
            for _ in range(100):
                text = c.create_unicode_buffer(4096)
                user.SendMessageW(wt.HWND(user.GetDlgItem(hwnd, 60)), 13, len(text), text)
                if 'body' in text.value:
                    break
                time.sleep(.1)
            else:
                raise RuntimeError("Missing Elements report")
            command(hwnd, 62)
            time.sleep(.4)
            if user.IsWindowVisible(user.GetDlgItem(hwnd, 58)):
                raise RuntimeError("DevTools failed to close")
            print("Native dock opened, reported and closed", flush=True)
        return dict(engine=engine, first_page_s=startup, samples=rows)
    finally:
        if hwnd and proc.poll() is None and window(proc.pid) == hwnd:
            children = root.children(recursive=True)
            user.PostMessageW(hwnd, 0x10, 0, 0)
            proc.wait(timeout=30)
            _, alive = psutil.wait_procs(children, timeout=12)
            # Only test children observed before closing Carbon, still running
            # under this exact temporary profile. Never touch user windows.
            for child in alive:
                try:
                    expected = str(profile / "WebView2").casefold()
                    if (child.name().lower() == "msedgewebview2.exe"
                            and any(arg.casefold() == "--user-data-dir=" + expected
                                    for arg in child.cmdline())):
                        child.terminate()
                except (psutil.NoSuchProcess, psutil.AccessDenied):
                    pass
            psutil.wait_procs(alive, timeout=10)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--engine', choices=APPS)
    parser.add_argument('--preview', action='store_true', help='Verify and run the extracted Compatibility preview')
    parser.add_argument('--skip-unload', action='store_true')
    parser.add_argument('--accessibility-only', action='store_true')
    parser.add_argument('--seconds', type=int, default=8)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if args.seconds < 1:
        parser.error('Use at least one second')
    results = dict(logical_cpus=psutil.cpu_count(), runs=[])
    with ExitStack() as stack:
        if args.preview:
            if args.engine == 'servo':
                parser.error('The preview package uses Compatibility')
            subprocess.run([sys.executable, ROOT / 'tools/package-preview.py', '--verify-only'], check=True)
            args.engine = 'compat'
            extracted = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix='Carbon preview ')))
            archive = ROOT / 'dist/Carbon-Compatibility-windows-x64-preview.zip'
            with zipfile.ZipFile(archive) as package:
                package.extractall(extracted)
            APPS['compat'] = extracted / 'carbon-compat.exe'
        server = stack.enter_context(ThreadingHTTPServer(('127.0.0.1', 0), Fixture))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            for engine in ([args.engine] if args.engine else APPS):
                folder = 'Carbon' if engine == 'servo' else 'CarbonCompatibility'
                base = Path(os.environ['LOCALAPPDATA']) / folder / 'profiles'
                base.mkdir(parents=True, exist_ok=True)
                with temporary_profile(base) as path:
                    results['runs'].append(run(engine, args.seconds, server, Path(path)))
                    args.output.write_text(json.dumps(results, indent=2))
        finally:
            server.shutdown()
