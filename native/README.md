# Carbon Native

This experimental edition uses a Rust browser shell, a modified Servo engine and a separate JavaScript engine. It has its own tabs, site tiles, filter lists, history and settings. The system's web view handles websites by default: WebView2 on Windows, WebKitGTK on Linux and WKWebView on macOS. Use test pages and avoid private data, passwords and financial sites.

## Install on Windows

Open `dist/native/Installer.exe` on the machine where you built it. The installer includes the optimized x64 browser, filter lists, licenses and modified SVG source. You do not need Rust or Python to run the installed copy. Close Carbon Native first. Launch **Carbon Native** from Start after installation. Use Windows Settings → Apps → Installed apps to uninstall. Your browsing profile stays in place.

The installer is unsigned and Windows may show a publisher warning. Check the SHA-256 against `Installer.exe.sha256` before sharing the file.

## WebGL on Windows

When a web page has focus, use Ctrl+L, Ctrl+K, Ctrl+E or F6 for the address bar. Ctrl+Page Up and Ctrl+Page Down step through tabs, Ctrl+F4 closes the current tab, and F11 toggles fullscreen. Ctrl+N and Ctrl+Shift+N open regular and private windows. Ctrl+Shift+B toggles the bookmarks bar. AltGr input is left to the page.

Carbon Native opens all HTTP and HTTPS websites in the installed Microsoft Edge WebView2 Runtime by default, including YouTube and TechFoundry. It draws the whole page inside Carbon's Rust window. The tabs, address bar and new tab page remain native. The runtime is a separate prerequisite and isn't bundled in the installer. Local files, measurement and PDF export still use Servo.

Press **Ctrl+Shift+E** on a web page to reload it with the other engine. Save unsent forms first. Switching resets the tab's back stack. New address-bar navigations use the engine selected in **Settings → Default web engine** (Ctrl+,). Choose Servo to try it across sites. Existing pages keep their engine until navigation. The two engines have separate site data. Private windows request an InPrivate controller. If WebView2 cannot start, the tab falls back to Servo in the same browsing mode.

Address-bar navigation reuses the current WebView2 controller and back stack. Hidden tabs request WebView2's low memory target. This is a hint, not a hard RAM limit. The default rest delay is five minutes. With Automatic selected on Windows, older WebView2 tabs get their first check after 90 seconds at 4–5 tabs, 45 seconds at 6–7 tabs and 30 seconds at 8 or more. The most recently left web view keeps its five-minute delay. Click **Background tabs** in Settings to cycle through Automatic, 1, 5 or 15 minutes and Never. Setting `sleep_after_minutes` explicitly overrides this policy, including zero to disable resting. Eligible tabs release their controller and reload at the saved scroll position on selection. A reload can lose transient page state. The checks look for common risks such as forms, media, frames and session storage. A tab that would lose something is suspended instead and keeps its memory: one with a back or forward history, edited fields or session storage, one in a private window, and the last web view there is. A tab that plays something stays awake. A minimized window hides its page. Video resolution, ads, buffering and other tabs affect actual usage.

If a WebView2 page renderer exits, Carbon attempts one reload using the same controller. A second failure or loss of the browser process leaves the tab available for manual reload. Press F5 to retry. Manual reload or a new address-bar navigation resets the retry allowance. Unsaved form content may be lost.

To test recovery, run `node native/tests/recovery.mjs .local/target/release/carbon-native.exe` from the project root with Node 22.4 or newer. A disposable profile opens a loopback page and enables a temporary local debugging port. The test deliberately stops the page renderer twice, checks that its cookie survives the first reload and verifies the second failure stops at a crash message.

WebView2 tabs share separate cookies and site storage under `%LOCALAPPDATA%\Carbon Native\WebView2`. Native extensions and Servo filter lists don't run inside them. Clearing Servo data doesn't clear this folder. To reset these tabs' site data, close Carbon Native and remove only that WebView2 folder.

## Linux and macOS

Websites open in WebKitGTK 4.1 on Linux and WKWebView on macOS, through [wry](https://github.com/tauri-apps/wry). Ctrl+Shift+E switches a tab to Servo and back. The browser's shortcuts, find on page, zoom, printing, private windows and crash recovery work as they do for WebView2. Extensions only reach Servo tabs.

- WebKitGTK can only be placed inside another toolkit's window on X11. On Wayland, Carbon therefore runs through XWayland. Set `CARBON_WAYLAND=1` to stay on Wayland with Servo for every page. Without an X server Carbon does the same by itself.
- Hidden tabs close their web view after the sleep time and come back with their history and scroll position. Tabs with edited fields, playing media, session storage or a changing title stay awake.
- Cookies and site storage are in `~/.local/share/carbon-native/WebKit` on Linux and in the system's default store on macOS. Private windows keep nothing.
- Ads and trackers are blocked with the same lists as in Servo tabs. `content_rules.rs` translates them to WebKit's own rules, which WebKit compiles once for each version of the lists. That takes about 20 seconds of one core on the very first start, and pages opened until then show ads. YouTube also gets Carbon's script that skips ads. The shield turns blocking off for a site. It does not count what was blocked in these tabs.
- WebKit's rules know less than the lists: rules that replace scripts or change addresses are left out, and an exception only works for rules of the same kind.
- Downloads are in Carbon's list. On macOS, a download that is cancelled there goes on until WebKit is done with it.
- On Linux, menus and lists open over the page. On macOS and Windows the page is hidden while one is open.
- Video in WebKitGTK needs GStreamer's plugins: `gst-plugins-good gst-plugins-bad gst-libav` on Arch, `gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav` on Debian and Ubuntu. Without them YouTube says that the browser can't play the video.

## Build on Linux

Install Rust through rustup, Python 3.10 or newer, Clang, CMake, pkg-config and the development files of WebKitGTK 4.1, GTK 3, fontconfig and FreeType. On Arch these are `clang cmake pkgconf webkit2gtk-4.1 fontconfig freetype2`. On Debian and Ubuntu they are `clang cmake pkg-config libwebkit2gtk-4.1-dev libfontconfig-dev libfreetype-dev`.

```sh
python3 -B native/prepare.py --build
python3 -B native/test_prepare.py
python3 -B native/tests/webkit.py .local/target/release/carbon-native
.local/target/release/carbon-native
```

The last test needs xdotool, and Xvfb or Xwayland. It opens local pages in an X server and profile of its own and checks focus, shortcuts, shared cookies, crash recovery and shutdown. `webkit_tabs.py` checks resting and private tabs, and `webkit_features.py` ad blocking, downloads, icons and menus. With Xwayland their windows are on your desktop, so leave the mouse and keyboard alone meanwhile.

`native/tests/smoke.py` tries a finished build on any of the three systems in about a minute.

## Preview 9 checks on Windows

Run these in PowerShell from the repository root with a release build, Python and Node.js 22 or newer. Each browser test uses a temporary profile. Leave the window visible and at its default size. The YouTube tests require a working internet connection. Close other heavy apps and let the compiler finish before comparing runs.

```powershell
$exe = ".local/target/release/carbon-native.exe"
python -B native/tests/tasks.py $exe
node native/tests/paused_video.mjs
python -B native/tests/youtube_perf.py $exe --verify
python -B native/tests/youtube_queue.py $exe --eager
python -B native/tests/youtube_queue.py $exe
```

The task manager test opens a local page and Settings, reads native process counters, switches tabs and closes the selected tab. The video test loops a short muted clip, measures playback and a paused background tab separately, then checks that the same player resumes at its previous position. The probe disconnects during the pause. The `--verify` option also checks the tab states in Task Manager and measures continued background playback without restarting the player. Omit that option to measure an older build.

The queue test opens three copies of a watch link by middle-clicking a bookmark while a local page stays in front. Compare the five-minute timer (`--eager`) with Automatic (default). Use `--baseline` on an older build without Task Manager. The test checks that selecting the first link opens the video.

Windows process counters cover Carbon and its Carbon/WebView2 descendants. The scripts sample every two seconds for at least 16 seconds, average private working set and private commit in MiB and report CPU time as a percentage of one logical core. CPU deltas cover only processes present in consecutive samples. A short live clip does not establish HD or long-form video performance.

### Preview 9 local Windows results

The comparison used the previous local Windows executable and the optimized Preview 9 development build on the same PC. The three-link test kept a local page visible. The other tests used the same muted 320-pixel-wide YouTube clip. The table shows medians for three successful playback runs per build, plus the range across two queue runs per build. CPU is a percentage of one logical core.

| Scenario | Private RAM, previous → Preview 9 | Private commit, previous → Preview 9 | CPU, previous → Preview 9 |
|---|---:|---:|---:|
| Three background video links | 737–881 → 153 MiB | 1,005–1,145 → 341 MiB | 6.79–74.54% → 0.19–0.77% |
| Playing in front | 654 → 668 MiB | 886 → 896 MiB | 24.60% → 5.27% |
| Paused behind Settings | 271 → 229 MiB | 758 → 669 MiB | 1.56% → 0.84% |

The largest difference came from delaying work. Task Manager showed all three links as unloaded until selection, and the selected video opened. With the five-minute timer on the same Preview 9 build the three links loaded immediately, averaging 776 MiB private RAM, 1,033 MiB commit and 17.34% CPU in one run.

Foreground RAM rose about 14 MiB. Playback CPU varied widely (5.95–59.46% on the previous build and 3.53–10.16% on Preview 9), so these measurements cannot establish a general playback speedup. Paused private RAM ranged from 200–271 MiB previously and 228–232 MiB on Preview 9. All three successful Preview 9 runs restored the same paused player and position, then recorded 20.8–22.1 seconds of continued playback while hidden. One earlier Preview 9 attempt failed to establish decoded playback within the probe window. Its cause is unknown and it is excluded from the medians.

The separate nine-tab local test (`webview_memory.py` with its shortened timer) went from 267 to 247 MiB private RAM, 754 to 502 MiB committed and 15 to 9 processes. Idle CPU was 1.04% of one logical core over 12 seconds. Reloaded pages recovered their scroll position. The unsent draft and session storage survived. Settings persistence, Servo bookmark navigation and deferred WebView2 startup pages also passed.

## Preview 8 checks on Windows

Open `carbon://settings` with Ctrl+, and `carbon://bookmarks` with Ctrl+Shift+O. Both pages use the same native drawing code as History and Downloads. Ctrl+F searches the current page. Use Page Up and Page Down for more results. The Bookmarks page covers the bar and other bookmarks, including nested folders. Select **Edit** to change a bookmark. The page offers Undo when available.

The preferences check changes two settings in a temporary profile, opens a nested bookmark after restarting with Servo, and verifies that WebView2 startup pages load on demand. It sends clicks directly to the test window. Leave its window size and layout unchanged while it runs.

Run from the repository root after a release build. Each check uses a disposable profile. The page test serves a local attachment with a unique filename and removes its test file from the default Downloads folder after checking the bytes.

```powershell
python -B native/tests/preferences.py .local/target/release/carbon-native.exe
python -B native/tests/library.py .local/target/release/carbon-native.exe
python -B native/tests/webview_memory.py .local/target/release/carbon-native.exe --defaults --measure
```

Use `--keys` with the page test for foreground shortcut checks. The memory check opens nine synthetic local pages and measures the process tree after loading and again 70 seconds later. It reports private working set, private committed bytes and process count. It samples the CPU time of those processes over 12 seconds as a percentage of one logical core. Omit `--measure` to also check scroll restoration, a draft and session storage. The memory test selects tabs in its own window. Keep the original horizontal layout during this check.

### Local nine-tab measurements

| Windows build | Private working set after load / after 70 s | Private committed after load / after 70 s | Processes |
|---|---|---|---|
| Preview 6 | 294 / 288 MiB | 753 / 755 MiB | 15 → 15 |
| Preview 7 first build | 259 / 273 MiB | 761 / 511 MiB | 15 → 9 |
| Preview 7 revised build | 247 / 175 MiB | 745 / 494 MiB | 15 → 9 |

### Preview 8 comparison on the same Windows PC

| Build | Private working set after load / after 70 s | Private committed after load / after 70 s | Processes | Idle CPU, one core |
|---|---|---|---|---|
| Preview 7 baseline | 262 / 246 MiB | 764 / 511 MiB | 15 → 9 | 0.64% |
| Preview 8, run 1 | 262 / 169 MiB | 754 / 509 MiB | 15 → 9 | 1.41% |
| Preview 8, run 2 | 260 / 167 MiB | 763 / 509 MiB | 15 → 9 | 1.16% |
| Preview 8, run 3 (updated restore check) | 273 / 170 MiB | 774 / 509 MiB | 15 → 9 | 0.64% |

Private RAM was lower across these Preview 8 samples. Committed memory and process counts were similar. Idle CPU was higher in the first two runs and matched the baseline in the third. Carbon's main process accounted for 0.13% of one core in the second sample and rounded to 0.00% in the third. The measurements do not show an overall CPU improvement.

The first restore check waited for a scroll event at exactly 700 CSS pixels and timed out. Run 3 used an updated test page that reports the final scroll position after loading, with a one-pixel tolerance for display scaling. It also checks that the draft and session-storage pages kept the same document and data. These checks passed with the automatic timer and in a separate run with an explicit 30-second timer. The latter used a different 45-second measurement window (239 MiB private working set, 493 MiB committed and 4.00% idle CPU).

These are individual runs of the local fixture above. Windows can move memory between RAM and disk, so the working set varies substantially. The process count and committed memory were more consistent. This measures the tradeoff of releasing idle web views earlier. Returning to a released tab requires reloading it. No YouTube or real-world speed improvement is established by this test.

### Preview 8 CPU and live site checks on Windows

A local Servo page filled a 1024 × 512 canvas on every animation frame. Before the minimize fix, the main process consumed 169.81% of a logical core over 12 seconds while minimized. The installed build rounded to 0.00% over 12 seconds, the frame counter held steady and drawing resumed on restore. The first measurement used Windows process counters and the final check read CPU times directly from the test process handle. This comparison covers an animated page in a minimized window. Visible playback, idle web tabs and other machines can have very different CPU use.

F11 expanded a local page from 649 to 1,018 CSS pixels in height and returned it to 649. Carbon now clears a pending toolbar redraw when the toolbar is hidden in fullscreen.

On the live TechFoundry homepage, the installed WebView2 build recorded 5,330 WebGL draws before wheel input and 9,542 after it. The processor model moved as the page scrolled. In Servo the canvas scrolled fully out of view and paused. The counter advanced from 6,890 to 7,540 after returning to the top. Draw counts establish rendering activity. They do not measure frame rate or prove that every animation is identical across engines.

The installed Servo build played the muted YouTube clip at 320 × 240. The test requires at least 20 seconds of accumulated progress with increasing frame counts across loops. WebView2 kept the YouTube homepage responsive for 130 seconds. On the watch page, the muted 320-pixel-wide clip was looped for 95 seconds. The last three samples reported 1,442, 1,457 and 1,472 total frames. Private working set across Carbon and its WebView2 children peaked at 770.3 MiB and ended at 438.2 MiB. Processes still present at the end had used 49.28 CPU seconds, including startup. This excludes processes that exited earlier. A short low-resolution clip does not establish support for HD, DRM or uninterrupted long-form playback.

The installer check verified version `0.1.0-preview.8`, the executable and selected file hashes, Settings and Bookmarks, deferred startup tabs, WebGL 1 and 2, ten-tab visibility, renderer recovery, private profile isolation and uninstall. Servo emitted profiler and WebGL thread warnings when the WebView2 TechFoundry test window closed. The test completed and no crash was observed during browsing.

## Build on Windows

1. Install Git, Python 3.10 or newer and Rust through rustup. Python selects build settings and stages the filter lists and notices. The browser runs in Rust.
2. Install Visual Studio 2022 Build Tools with Desktop development with C++ and the Windows SDK. Install CMake, Ninja and LLVM 20. Add their executable folders to PATH and point LIBCLANG_PATH to the folder containing libclang.dll. The Microsoft C++ headers in Build Tools 14.44 require Clang 19 or newer.
3. Double-click **Open Carbon Native.cmd** in the main folder. If the executable is missing, it builds the development version and opens it automatically. Keep the window open during compilation. The first run can take a long time. If interrupted, double-click again to resume. The launcher uses the local tools in `.local/engine-tools` when available.

For an optimized release build, open PowerShell in the main Carbon folder and run these commands in order.

```powershell
rustup toolchain install nightly-2026-12-17 --profile minimal --component rustfmt,clippy
python native/prepare.py
python -B native/test_prepare.py
python native/prepare.py --build
```

Double-click **Open Carbon Native.cmd** in the main folder. It prefers the release build. For a faster development build use `python native/prepare.py --debug`. Binaries appear in `.local/target/release` or `.local/target/debug`. Keep the adjacent lists and notices folders with the executable.

Windows stores this edition’s data under `%LOCALAPPDATA%\Carbon Native`. App updates are manual. Filter lists can refresh independently. To share a problem report, review the contents and select a recipient in your own mail app.

## Package and test

The release build uses Rust optimization level 3 and stripped symbols. With 24 GB of memory or more it also uses one code generation unit per crate and thin link-time optimization across crates. Smaller PCs use eight units and skip the cross-crate step to stay within their memory. The number of parallel jobs follows the memory and processor. Set `CARGO_BUILD_JOBS` or the `CARGO_PROFILE_RELEASE_*` variables to choose for yourself. Development builds include extra assertions. The browser is mostly Rust with some native C and C++ dependencies.

To produce the installer, install Inno Setup 6 and cargo-about 0.9.3, then run the following from the Carbon folder. The packager finds ISCC.exe on PATH or under `.local/installer/inno/tools`. It generates license notices from the locked dependencies.

```powershell
python -B native/installer.py --no-site
./native/tests/installer.ps1 -Preview8 -YouTube -TechFoundry -Stability
```

The `--no-site` flag leaves the sibling website alone. The `-Preview8` switch checks Settings, Bookmarks, startup tabs, minimized animations, and live Servo browsing. The test compares the installed version with the setup metadata and hashes the installed browser and selected support files against the build.

To run just the new browser tests on Windows, use the following commands. Leave the test window alone until it closes. The minimized test opens an animated local canvas and checks that the frame counter pauses and resumes. It reports main-process CPU time over 12 seconds. The Servo test loads a temporary observer extension for the two public test pages. It uses an empty profile and checks video time and frame counts on YouTube and WebGL draws before and after scrolling on TechFoundry. No extension is installed in your profile.

```powershell
python -B native/tests/minimized.py .local/target/release/carbon-native.exe
python -B native/tests/servo_live.py .local/target/release/carbon-native.exe
```

The full installer test installs a temporary copy and verifies the files, launch, YouTube home page, muted playback and uninstall. The test uses a separate registration and skips shortcuts to preserve existing installations. Add `-Stability` for ten tabs, crash recovery and private profile checks. Use `-PlaybackRuns 2` to repeat playback in separate profiles. Include `-YouTube` to also check the home page. Playback needs Node.js 22.4 or newer and WebView2. A temporary profile exposes a loopback debugging port to measure progress and decoded frames on a muted looping clip. Logs and samples stay under `.local/native-smoke`. The counters follow Carbon and its WebView2 children. Private working set excludes shared pages, while summed working set can count them more than once. Consent screens, network issues and regional playback restrictions can affect the live checks.

The optional `-TechFoundry` check requires Node.js 22.4 or newer and the WebView2 Runtime. It uses a temporary profile with a loopback debugging port to count real site WebGL draws and save screenshots before and after wheel input under `.local/techfoundry-*`. Run the commands from the repository root. Normal launches don't enable the debugging port.

To check HTTP routing and private window isolation locally, run `node native/tests/private.mjs .local/target/release/carbon-native.exe`. The test opens four windows in sequence against a loopback server. It checks that regular cookies and local storage persist and that private sessions cannot read them or each other's data.

### Packages for every system

`python3 -B native/package.py` makes the `.deb` and the archive on Linux, or the disk image on a Mac, in `dist/native`. Build the Linux packages on Ubuntu 22.04, because a program needs at least the glibc that it was linked with.

The workflow `.github/workflows/package.yml` does this for all three systems, installs the results and runs the tests. Start it from the Actions page, or push to `package/all`, `package/linux`, `package/macos` or `package/windows`. It attaches the packages to the run and publishes nothing. In a private repository a full run uses many of the month's free minutes, because minutes on a Mac count ten times and on Windows twice. The version is `VERSION` in `prepare.py`.

### Windows release measurements

For Phase 1 startup checks, run `./native/tests/startup.ps1` from the repository root after a release build. It launches three fresh profiles, times the first responsive new-tab window, waits three seconds, then samples CPU for eight seconds. Results go to `.local/startup-*/startup.csv`. The test reports the main process only and does not flush Windows disk caches or measure first paint.

Before the Phase 1 fixes, the three runs took 3,450, 1,176 and 1,147 ms. Median idle CPU was 0.78% of one core (range 0.59–5.46%) and median working set was 141.6 MiB. Recheck on the same machine before drawing conclusions about small changes.

After deferring Servo filter parsing and painting before showing the window, three launches on the same PC took 1,241, 1,070 and 1,049 ms. Median idle CPU was 0.39% of one core and median working set was 125.1 MiB. The filter worker starts before creating the first Servo view. Hidden jobs and sessions with extensions retain eager loading.

Run `./native/tests/flash.ps1 -Exe .local/target/release/carbon-native.exe` with the desktop visible. The test opens a private window and delays a dark local page for two seconds. It checks a single client-area pixel when the test window covers it. The previous release showed white in 30 of 116 samples, and this release showed white in 0 of 96 samples. This check does not cover every frame, website or display.

Run `node native/tests/tabs.mjs .local/target/release/carbon-native.exe` to open ten small local HTTP pages in a fresh profile. The test opens each address through Carbon’s normal single-instance path, checks that only the newest page is visible after every switch, and measures private working set for Carbon and its WebView2 children after four seconds at one and ten tabs. Add a number from 2 to 30 to change the tab count. These pages do not simulate video or graphics-heavy sites.

Run `python -B native/tests/webview_memory.py .local/target/release/carbon-native.exe` to measure nine tabs before and after they rest. It also checks that a closed tab comes back where it was and that drafts and session storage are kept. It presses keys, so leave the computer alone for the two minutes it takes.

Three alternating runs of the build before and after this change on one GitHub machine, with nine small pages of which eight rest:

| Resting tabs | Processes | Reserved memory, MiB | In memory right then, MiB |
|---|---:|---:|---:|
| Only suspended | 15, 15, 15 | 548, 538, 544 | 125, 190, 192 |
| Closed where nothing is lost | 9, 9, 9 | 297, 299, 304 | 155, 152, 154 |

What is in memory varies, because Windows moves parts of hidden pages out by itself. Settings of the engine (`--process-per-site`, `--enable-low-end-device-mode`, no spare renderer) made no difference and are not used.

To run the keyboard mapping tests separately on Windows, use the following commands from the repository root after setup.

```powershell
rustc --edition 2024 --test native/browser/src/tabs/shortcuts.rs -o .local/keys-test.exe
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

## Maintaining the source

The complete Rust workspace is in [browser/](browser/). Edit the files there directly. The build uses the local source tree and Cargo.lock. A first build still needs the toolchain and third-party dependencies. See the [source and license notices](../docs/notices/SOURCE.txt).

The root [Carbon license](../LICENSE) is AGPL v3. The installer includes it as `notices/Carbon-AGPL-3.0.txt` alongside the MIT notice, BSD-3-Clause JavaScript engine license and MPL-2.0 Servo license. The vendored libraries and filter lists have separate notices. The native installer includes the modified MPL-covered source. Review the notices and source availability before public distribution.
