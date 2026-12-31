"""Measure a local animated Servo document while minimized, then check recovery."""
from ctypes import byref, c_uint64, create_unicode_buffer, windll
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import time

from window_fixture import user, window


def cpu_seconds(process):
    creation, exit_time, kernel, user_time = (c_uint64() for _ in range(4))
    if not windll.kernel32.GetProcessTimes(int(process._handle), byref(creation),
                                           byref(exit_time), byref(kernel), byref(user_time)):
        raise OSError("Unable to read Carbon CPU time")
    return (kernel.value + user_time.value) / 1e7

with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
    data = Path(folder) / "Carbon Native"
    data.mkdir()
    (data / "settings.json").write_text("{}")
    site = Path(folder) / "animation.html"
    site.write_text("""<!doctype html><title>Loading</title>
        <canvas width="1024" height="512"></canvas>
        <script>
        const c = document.querySelector('canvas').getContext('2d');
        let n = 0;
        function frame() {
          c.fillStyle = 'hsl(' + (++n % 360) + ',30%,30%)';
          c.fillRect(0, 0, 1024, 512);
          if (n % 15 === 0) document.title = 'Animating ' + n;
          requestAnimationFrame(frame);
        }
        frame();
        </script>""")
    process = subprocess.Popen([str(Path(sys.argv[1]).resolve()), site.as_uri()],
                               env={**os.environ, "LOCALAPPDATA": folder})
    try:
        handle = window(process, "Animating ")
        time.sleep(2)
        title = create_unicode_buffer(300)
        assert user.PostMessageW(handle, 0x112, 0xF020, 0)  # SC_MINIMIZE
        time.sleep(2)
        assert user.IsIconic(handle), "Could not minimize test window"
        user.GetWindowTextW(handle, title, len(title))
        paused = title.value
        start = time.monotonic()
        baseline = cpu_seconds(process)
        for _ in range(12):
            time.sleep(1)
            assert process.poll() is None, "Browser exited while minimized"
            assert user.IsIconic(handle), "Restored early"
        usage = 100 * (cpu_seconds(process) - baseline) / (time.monotonic() - start)
        print(f"Main process CPU minimized: {usage:.2f}% of one logical core", flush=True)
        user.GetWindowTextW(handle, title, len(title))
        assert paused == title.value, (paused, title.value)
        print("PASS animation paused", paused, flush=True)
        assert user.PostMessageW(handle, 0x112, 0xF120, 0)  # SC_RESTORE
        time.sleep(1)
        assert not user.IsIconic(handle)
        user.GetWindowTextW(handle, title, len(title))
        before = title.value
        time.sleep(3)
        user.GetWindowTextW(handle, title, len(title))
        assert title.value.startswith("Animating ") and title.value != before, (before, title.value)
        print("PASS visible animation resumed", before, "to", title.value)
    finally:
        if process.poll() is None:
            process.terminate()
        process.wait(15)
