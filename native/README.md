# Carbon Native

This experimental edition uses a Rust browser shell, a modified Servo engine and a separate JavaScript engine. It has its own tabs, site tiles, filter lists, history and settings. WebView2 handles websites by default. Use test pages and avoid private data, passwords and financial sites.

## Install on Windows

Open `dist/native/Installer.exe` on the machine where you built it. The installer includes the optimized x64 browser, filter lists, licenses and modified SVG source. You do not need Rust or Python to run the installed copy. Close Carbon Native first. Launch **Carbon Native** from Start after installation. Use Windows Settings → Apps → Installed apps to uninstall. Your browsing profile stays in place.

The installer is unsigned and Windows may show a publisher warning. Check the SHA-256 against `Installer.exe.sha256` before sharing the file.

## WebGL on Windows

When a web page has focus, use Ctrl+L, Ctrl+K, Ctrl+E or F6 for the address bar. Ctrl+Page Up and Ctrl+Page Down step through tabs, Ctrl+F4 closes the current tab, and F11 toggles fullscreen. Ctrl+N and Ctrl+Shift+N open regular and private windows. Ctrl+Shift+B toggles the bookmarks bar. AltGr input is left to the page.

Carbon Native opens all HTTP and HTTPS websites in the installed Microsoft Edge WebView2 Runtime by default, including YouTube and TechFoundry. It draws the whole page inside Carbon's Rust window. The tabs, address bar and new tab page remain native. The runtime is a separate prerequisite and isn't bundled in the installer. Local files, measurement and PDF export still use Servo.

Press **Ctrl+Shift+E** on a web page to reload it with the other engine. Save unsent forms first. Switching resets the tab's back stack. Entering another web address defaults to WebView2 again. Private windows request an InPrivate controller. If WebView2 cannot start, the tab falls back to Servo in the same browsing mode.

Address-bar navigation reuses the current WebView2 controller and back stack. Hidden tabs and YouTube request WebView2's low memory target. This is a hint, not a hard RAM limit. Video resolution, ads, buffering and other tabs affect actual usage.

If a WebView2 page renderer exits, Carbon attempts one reload using the same controller. A second failure or loss of the browser process leaves the tab available for manual reload. Press F5 to retry. Manual reload or a new address-bar navigation resets the retry allowance. Unsaved form content may be lost.

To test recovery, run `node native/tests/recovery.mjs .local/upstream/target/release/carbon-native.exe` from the project root with Node 22.4 or newer. A disposable profile opens a loopback page and enables a temporary local debugging port. The test deliberately stops the page renderer twice, checks that its cookie survives the first reload and verifies the second failure stops at a crash message.

WebView2 tabs share separate cookies and site storage under `%LOCALAPPDATA%\Carbon Native\WebView2`. Native extensions and Servo filter lists don't run inside them. Clearing Servo data doesn't clear this folder. To reset these tabs' site data, close Carbon Native and remove only that WebView2 folder.

## Build on Windows

1. Install Git, Python 3.10 or newer and Rust through rustup. Python only prepares the source and build files. The browser runs in Rust.
2. Install Visual Studio 2022 Build Tools with Desktop development with C++ and the Windows SDK. Install CMake, Ninja and LLVM 20. Add their executable folders to PATH and point LIBCLANG_PATH to the folder containing libclang.dll. The Microsoft C++ headers in Build Tools 14.44 require Clang 19 or newer.
3. Double-click **Open Carbon Native.cmd** in the main folder. If the executable is missing, it builds the development version and opens it automatically. Keep the window open during compilation. The first run can take a long time. If interrupted, double-click again to resume. The launcher uses the local tools in `.local/engine-tools` when available.

For an optimized release build, open PowerShell in the main Carbon folder and run these commands in order.

```powershell
rustup toolchain install nightly-2026-12-17 --profile minimal --component rustfmt,clippy
python native/prepare.py
python -B native/test_prepare.py
python native/prepare.py --build
```

Double-click **Open Carbon Native.cmd** in the main folder. It prefers the release build. For a faster development build use `python native/prepare.py --debug`. Binaries appear in `.local/upstream/target/release` or `.local/upstream/target/debug`. Keep the adjacent lists and notices folders with the executable.

Windows stores this edition’s data under `%LOCALAPPDATA%\Carbon Native`. App updates are manual. Filter lists can refresh independently. To share a problem report, review the contents and select a recipient in your own mail app.

## Package and test

The release build uses Rust optimization level 3, eight code generation units per crate and stripped symbols. It skips cross-crate link-time optimization to keep the build within the memory available on a 16 GB PC. Development builds include extra assertions. The browser is mostly Rust with some native C and C++ dependencies.

To produce the installer, install Inno Setup 6 and cargo-about 0.9.3, then run the following from the Carbon folder. The packager finds ISCC.exe on PATH or under `.local/installer/inno/tools`. It generates license notices from the locked dependencies.

```powershell
python -B native/installer.py
./native/tests/installer.ps1 -YouTube -TechFoundry -Stability
```

The test installs a temporary copy and verifies the files, launch, YouTube home page, muted playback and uninstall. The test uses a separate registration and skips shortcuts to preserve existing installations. Add `-Stability` for ten tabs, crash recovery and private profile checks. Use `-PlaybackRuns 2` to repeat playback in separate profiles. Include `-YouTube` to also check the home page. Playback needs Node.js 22.4 or newer and WebView2. A temporary profile exposes a loopback debugging port to measure progress and decoded frames on a muted looping clip. Logs and samples stay under `.local/native-smoke`. The counters follow Carbon and its WebView2 children. Private working set excludes shared pages, while summed working set can count them more than once. Consent screens, network issues and regional playback restrictions can affect the live checks.

The optional `-TechFoundry` check requires Node.js 22.4 or newer and the WebView2 Runtime. It uses a temporary profile with a loopback debugging port to count real site WebGL draws and save screenshots before and after wheel input under `.local/techfoundry-*`. Run the commands from the repository root. Normal launches don't enable the debugging port.

To check HTTP routing and private window isolation locally, run `node native/tests/private.mjs .local/upstream/target/release/carbon-native.exe`. The test opens four windows in sequence against a loopback server. It checks that regular cookies and local storage persist and that private sessions cannot read them or each other's data.

### Windows release measurements

For Phase 1 startup checks, run `./native/tests/startup.ps1` from the repository root after a release build. It launches three fresh profiles, times the first responsive new-tab window, waits three seconds, then samples CPU for eight seconds. Results go to `.local/startup-*/startup.csv`. The test reports the main process only and does not flush Windows disk caches or measure first paint.

Before the Phase 1 fixes, the three runs took 3,450, 1,176 and 1,147 ms. Median idle CPU was 0.78% of one core (range 0.59–5.46%) and median working set was 141.6 MiB. Recheck on the same machine before drawing conclusions about small changes.

After deferring Servo filter parsing and painting before showing the window, three launches on the same PC took 1,241, 1,070 and 1,049 ms. Median idle CPU was 0.39% of one core and median working set was 125.1 MiB. The filter worker starts before creating the first Servo view. Hidden jobs and sessions with extensions retain eager loading.

Run `./native/tests/flash.ps1 -Exe .local/upstream/target/release/carbon-native.exe` with the desktop visible. The test opens a private window and delays a dark local page for two seconds. It checks a single client-area pixel when the test window covers it. The previous release showed white in 30 of 116 samples, and this release showed white in 0 of 96 samples. This check does not cover every frame, website or display.

Run `node native/tests/tabs.mjs .local/upstream/target/release/carbon-native.exe` to open ten small local HTTP pages in a fresh profile. The test opens each address through Carbon’s normal single-instance path, checks that only the newest page is visible after every switch, and measures private working set for Carbon and its WebView2 children after four seconds at one and ten tabs. Add a number from 2 to 30 to change the tab count. These pages do not simulate video or graphics-heavy sites.

To run the keyboard mapping tests separately on Windows, use the following commands from the repository root after setup.

```powershell
rustc --edition 2024 --test native/shortcuts.rs -o .local/keys-test.exe
& ./.local/keys-test.exe
```

### Preview 5 measurements

The table shows MiB across Carbon and its WebView2 children on one Windows PC. Tests ran in separate fresh profiles. Playback used a muted, looping 320-pixel-wide YouTube clip for 95 seconds. The release executable matched the installed copy by SHA-256. These measurements do not establish HD playback performance.

| Test | Peak private | Final private | Peak summed working set | Final summed working set |
|---|---:|---:|---:|---:|
| New tab, 18 seconds | 65.2 | 64.2 | 128.5 | 127.5 |
| YouTube home, 130 seconds | 528.8 | 142.5 | 985.3 | 261.2 |
| Playback before changes | 761.7 | 237.6 | 1204.4 | 340.9 |
| Playback from release folder | 793.4 | 248.5 | 1200.9 | 396.8 |
| Installed playback 1 | 738.9 | 232.0 | 1214.4 | 338.6 |
| Installed playback 2 | 843.7 | 235.7 | 1284.6 | 351.7 |

Both installed repeats passed, recording 1,449 and 1,451 frames. The final private measurements were slightly below the baseline, but the direct run finished higher and the peaks varied. These runs do not establish a consistent playback memory improvement.

The installed ten-tab test measured 151.1 MiB private at one tab and 250 MiB at ten. A previous run reported no visible page at tab seven. Both the standalone and installed repeats passed. One installed playback launch and one new-tab launch stopped responding before the title changed. The cause remains unresolved. The tests stop on these failures.

## Maintaining the fork

The preparation script fetches [Sanderling at a pinned revision](https://github.com/sanderlingbrowser/sanderling/tree/e58fa355d0a5ce4626c8d88d5cbb0685f9652806) into the ignored `.local/upstream` folder. Edit the tracked files in `native/` to change future builds. The script stops if applying an overlay would overwrite an unknown local source edit. Keep the original license and copyright notices in place.

The shell uses the MIT license, the JavaScript engine uses BSD-3-Clause and the Servo components use MPL-2.0. The vendored libraries and filter lists have separate notices. The native installer includes the modified MPL-covered source and links to the pinned base. Review the notices and source availability before public distribution.
