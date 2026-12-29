"""Check resting and private tabs in WebKitGTK: python3 -B native/tests/webkit_tabs.py PROGRAM

Needs what webkit.py needs. Takes about half a minute."""
import contextlib
import http.server
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time

import webkit
from webkit import wait, tree, named, private_mib


@contextlib.contextmanager
def browser(program, number, *arguments, settings=None):
    screen = subprocess.Popen(["Xwayland", f":{number}", "-geometry", "1280x800"],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        env = {**os.environ, "DISPLAY": f":{number}", "XDG_DATA_HOME": folder,
               "XDG_CONFIG_HOME": folder, "XDG_CACHE_HOME": folder}
        data = Path(folder) / "carbon-native"
        data.mkdir()
        if settings:
            (data / "settings.json").write_text(json.dumps(settings))
        while not Path(f"/tmp/.X11-unix/X{number}").exists():
            time.sleep(0.05)
        process = subprocess.Popen([program, *arguments], env=env, stderr=subprocess.DEVNULL)

        def tool(*what):
            subprocess.run(["xdotool", *what], env=env, check=True)
        try:
            yield process, tool, env, data
        finally:
            process.terminate()
            try:
                process.wait(15)
            finally:
                process.kill()
                screen.terminate()


def resting(program, site, number):
    # About five seconds instead of five minutes.
    settings = {"sleep_after_minutes": 0.08}
    with browser(program, number, site + "calm", settings=settings) as (process, tool, env, _):
        wait("calm", "open")
        tool("mousemove", "300", "400", "click", "5", "click", "5", "click", "5")
        time.sleep(1)
        for name in ("typed", "shown"):
            tool("key", "ctrl+t")
            time.sleep(0.5)
            tool("type", "--delay", "15", site + name)
            tool("key", "Return")
            wait(name, "open")
            time.sleep(1)
            if name == "typed":
                tool("mousemove", "300", "160", "click", "1")
                tool("type", "--delay", "30", "draft")
                wait("typed", "typed", lambda event: event["text"] == "draft")
        awake = named(tree(process.pid), "WebKitWebProcess")
        before = private_mib(tree(process.pid))
        time.sleep(9)
        left = named(tree(process.pid), "WebKitWebProcess")
        print(f"resting: {len(awake)} page processes became {len(left)}, "
              f"{before:.0f} MiB became {private_mib(tree(process.pid)):.0f}")
        assert len(left) == len(awake) - 1, "only the tab without a draft should rest"
        tool("key", "ctrl+1")
        wait("calm", "open")
        print("resting: a tab comes back when it is chosen")
        tool("key", "ctrl+2")
        wait("typed", "visibility", lambda event: event["state"] == "visible")
        tool("mousemove", "300", "160", "click", "1", "key", "End", "x")
        wait("typed", "typed", lambda event: event["text"] == "draftx")
        print("resting: an unsent draft is still there")


def private(program, site, number):
    with browser(program, number, "--private", site + "secret") as (process, tool, env, data):
        assert wait("secret", "open")["cookie"] == ""
        time.sleep(1)
        tool("key", "ctrl+t")
        time.sleep(0.5)
        tool("type", "--delay", "15", site + "second")
        tool("key", "Return")
        opened = wait("second", "open")
        assert "from=secret" in opened["cookie"], opened
        print("private: tabs of a private window share cookies")
    kept = [path for path in data.rglob("*") if "WebKit" in str(path)]
    assert not kept, kept
    print("private: nothing was written down")


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), webkit.Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    site = f"http://127.0.0.1:{server.server_port}/"
    program = str(Path(sys.argv[1]).resolve())
    numbers = (n for n in range(20, 90) if not Path(f"/tmp/.X11-unix/X{n}").exists())
    private(program, site, next(numbers))
    resting(program, site, next(numbers))
    print("PASS")


if __name__ == "__main__":
    main()
