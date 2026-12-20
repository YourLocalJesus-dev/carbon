# Carbon baseline on Windows

Phase 1 is in progress. [Chromium Dash](https://chromiumdash.appspot.com/fetch_releases?channel=Stable&platform=Windows&num=1) supplied Windows Stable 159.0.8154.113. Its [source version](https://chromium.googlesource.com/chromium/src/+/d5259508ce2741a8a95a777bc5322901f84ffbf2/chrome/VERSION) matched. Keep this comparison revision fixed for measurements. Recheck security updates before distribution.

## Local preflight

Windows x64, NTFS, 16 logical processors, 15.6 GiB RAM, Git 2.55.0 and Python 3.13.7 detected. Build mode stopped before checkout at 89.8 GiB free on C. No other local volume was available. No build or performance results yet.

Follow the [pinned Windows instructions](https://chromium.googlesource.com/chromium/src/+/d5259508ce2741a8a95a777bc5322901f84ffbf2/docs/windows_build_instructions.md). Provide at least 100 GiB free after tool installation for the script's conservative initial check. Leave extra room for build output. Install Visual Studio 2026 Desktop development with C++ and MFC/ATL, Windows 11 SDK 10.0.28000.2270 and Windows debugging tools 10.0.26100.3323 or higher. Put reviewed depot_tools first on PATH and initialize per upstream instructions. Check SDK servicing revision manually because the script detects only the header family.

Run from this repository in PowerShell 7. Plan prints commands without executing them. Build uses a new short path outside this repository, runs upstream hooks and limits compilation to four jobs for this machine. Inspect pinned DEPS and hook commands before running Build on a provisioned host.

~~~powershell
pwsh -File tools/baseline.ps1 -Mode Check
pwsh -File tools/baseline.ps1 -Mode Plan
pwsh -File tools/baseline.ps1 -Mode Build -Root C:\carbon-src
pwsh -File tools/baseline.ps1 -Mode Trace -Root C:\carbon-src -Workload startup
~~~

## Baseline protocol

Confirm the executable launches, loads a test page and closes cleanly. Record executable SHA-256, GN args, depot_tools revision, OS build, CPU, GPU and driver, screen resolution, refresh rate and power mode. Repeat on a second clean checkout before declaring Phase 1 complete.

Trace creates a fresh profile and requests a 60-second local startup trace under the checkout's runs directory. Workload names label runs only. Perform the actions manually. Keep the window open for 65 seconds, close it, then verify the trace opens in local Perfetto. Keep profiles and traces private.

| Workload | Action | Measurement |
|---|---|---|
| startup | Reboot first, launch to blank page | Process start to first visible frame |
| idle | Leave blank page untouched | CPU, wakeups and GPU activity over seconds 20–55 |
| scroll | Open a fixed local long page and page down once per second during seconds 15–45 | Median and p95 frame time |
| video | Play the same local 1080p WebM during seconds 15–55 | CPU, GPU and dropped frames |
| tabs | Open the same ten local pages in the same order by second 25 | Peak process-tree private bytes and GPU memory |

Freeze fixture hashes before testing. Repeat each workload five times with matching conditions. Save raw values and medians, collect separate Windows counters where traces lack data and mark unavailable values unmeasured. Set regression limits before testing Carbon changes.
