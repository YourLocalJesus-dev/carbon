"""Windows + Node 22+. Measure a muted YouTube clip in a temporary Carbon profile.
python -B native/tests/youtube_perf.py .local/target/release/carbon-native.exe
Keep Carbon visible and leave the test window alone during playback.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from window_fixture import rows, select_tab, user, wait_for, window

CLIP = "https://www.youtube.com/watch?v=jNQXAC9IVRw"
PROBE = Path(__file__).with_name("youtube.mjs")


def measure(pid, phase):
    # Sample all descendants, excluding other apps using the shared WebView2 runtime.
    script = r"""
        $ErrorActionPreference = 'Stop'
        $previous = @{}
        $seconds = 0
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $samples = @()
        $commit = @()
        do {
            $rows = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "Name LIKE 'carbon-native%' OR Name LIKE 'msedgewebview2%'")
            $ids = @(ROOT_PID)
            do {
                $new = @($rows | Where-Object { $_.CreatingProcessID -in $ids -and $_.IDProcess -notin $ids } | Select-Object -ExpandProperty IDProcess)
                $ids += $new
            } while ($new.Count)
            $group = @($rows | Where-Object { $_.IDProcess -in $ids })
            if ($group.Count -lt 2 -or ROOT_PID -notin $group.IDProcess) { throw 'Browser or runtime missing' }
            $now = @{}
            foreach ($row in $group) {
                $key = $row.IDProcess
                $now[$key] = $row.PercentProcessorTime
                if ($previous.ContainsKey($key) -and $now[$key] -ge $previous[$key]) {
                    $seconds += ($now[$key] - $previous[$key]) / 1e7
                }
            }
            if (!$previous.Count) { $timer.Restart() }
            $previous = $now
            $samples += ($group | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB
            $commit += ($group | Measure-Object PrivateBytes -Sum).Sum / 1MB
            if ($timer.Elapsed.TotalSeconds -ge 16) { break }
            Start-Sleep -Seconds 2
        } while ($true)
        $elapsed = $timer.Elapsed.TotalSeconds
        @{cpu = [math]::Round(100 * $seconds / $elapsed, 2)
          privateMiB = [math]::Round(($samples | Measure-Object -Average).Average, 1)
          commitMiB = [math]::Round(($commit | Measure-Object -Average).Average, 1)
          samples = $samples.Count
          duration = [math]::Round($elapsed, 1)} | ConvertTo-Json -Compress
    """.replace("ROOT_PID", str(pid))
    report = subprocess.check_output(["powershell", "-NoProfile", "-Command", script],
                                     text=True, timeout=40)
    print(phase, report.strip(), flush=True)
    return json.loads(report)


def check_player_tab(proc, exe, env, expected):
    subprocess.run([exe, "carbon://task-manager"], env=env, check=True, timeout=20)
    manager = window(proc, "Task manager -")
    tabs = user.GetDlgItem(manager, 101)
    try:
        listing = rows(tabs)
        print("YouTube tab", listing, flush=True)
        assert len(listing) == 2 and expected in listing[0] and "Active" in listing[1]
    finally:
        user.PostMessageW(manager, 0x10, 0, 0)
        wait_for(lambda: not user.IsWindow(manager))


def run(exe, folder):
    env = {**os.environ, "LOCALAPPDATA": folder, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS":
           "--remote-debugging-port=0 --remote-debugging-address=127.0.0.1"}
    proc = subprocess.Popen([exe, CLIP], env=env)
    player = None
    try:
        player = subprocess.Popen(["node", PROBE, "44", "pause"], env=env,
                                  stdout=subprocess.PIPE, text=True)
        for line in player.stdout:
            if "PASS decoded video" in line:
                break
        else:
            raise AssertionError("No decoded video")
        time.sleep(5)
        assert player.poll() is None
        measure(proc.pid, "Playing")
        log, _ = player.communicate(timeout=50)
        assert player.returncode == 0
        frames = [json.loads(line) for line in log.splitlines() if line.startswith("{")]
        assert len(frames) >= 25 and frames[-1]["frames"] > frames[0]["frames"] + 100
        print("PASS playback", frames[-1], flush=True)
        # Disconnect the probe before hiding. It must not keep the page awake.
        subprocess.run([exe, "carbon://settings"], env=env, timeout=20, check=True)
        handle = window(proc, "Settings -")
        time.sleep(20)
        measure(proc.pid, "Paused in background")
        verify = "--verify" in sys.argv
        if verify:
            check_player_tab(proc, exe, env, "Resting")
        select_tab(handle, 1, 2)
        subprocess.run(["node", PROBE, "10", "resume"], env=env, check=True, timeout=65)
        if verify:
            # No play() calls during this interval. Check the media clock even if the
            # browser stops drawing hidden frames.
            player = subprocess.Popen(["node", PROBE, "24", "background"], env=env,
                                      stdout=subprocess.PIPE, text=True)
            select_tab(handle, 2, 2)
            log, _ = player.communicate(timeout=60)
            assert player.returncode == 0, log
            print(log.strip().splitlines()[-1], flush=True)
            check_player_tab(proc, exe, env, "Background")
    finally:
        for child in (player, proc):
            if child and child.poll() is None:
                child.terminate()
                child.wait(15)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        run(str(Path(sys.argv[1]).resolve()), folder)
