# Carbon

A small web browser written in Rust, with its own tabs, bookmarks, history, session restore, settings and DevTools panel. The builds use different web engines and separate profiles.

| Build | Folder | Engine | Status |
|---|---|---|---|
| [Carbon Native](native/README.md) | `native/` | Custom Servo fork with optional WebView2 tabs | Windows preview, `dist/native/Installer.exe` |
| Carbon Compatibility | `compatibility/` | Microsoft Edge WebView2 (Chromium) | Recommended on Windows |
| Carbon (Servo) | `desktop/` | [Servo](https://servo.org) 0.9.0 | Windows, experimental |
| Carbon for Linux | `linux/` | GTK 3 and WebKitGTK 4.1 | Preview |

**Carbon Native on Windows** automatically opens TechFoundry in WebView2 in regular windows. Press **Ctrl+Shift+E** to switch engines on a web page. Switching reloads the page and resets its back stack. See [WebGL and separate site storage](native/README.md#webgl-on-windows).

These are development builds and have not had a security review. Avoid sensitive logins.

![Carbon's new tab page](docs/new-tab.png)

## Project layout

```
core/            Shared by all builds: address handling, bookmarks, history,
                 sessions, settings, the built-in pages and the page inspector
windows-ui/      Native Win32 toolbar, tabs and DevTools panel (both Windows builds)
compatibility/   WebView2 host: main.rs (app), browser.rs (tabs), tab.rs (one page)
desktop/         Servo host, plus local test pages in tests/
linux/           GTK host
tools/           Packaging, benchmark and environment scripts
docs/            Release checks, screenshots, third-party notices
*.cmd            Windows launchers for local builds
```

Each build is its own Cargo project with its own lockfile, so there is no root `Cargo.toml`.

## Run on Linux

Install Rust, a C toolchain and the GTK 3 and WebKitGTK 4.1 development packages. On Debian or Ubuntu these are `libgtk-3-dev` and `libwebkit2gtk-4.1-dev`. On Arch they are `gtk3` and `webkit2gtk-4.1`.

```sh
cargo run --release --locked --manifest-path linux/Cargo.toml
```

To build a Debian package (needs Python 3):

```sh
python3 tools/package-linux.py
sudo apt install ./dist/carbon-browser_amd64.deb
```

The Linux browser is a native Rust executable. Python is used only to assemble the Debian package. The Linux build shares the new tab page, settings, report catalog and session handling with Windows. It uses GTK for its toolbar and WebKitGTK to display websites.

With the amd64 package installed, launch **Carbon Browser** or type `carbon-browser`. To check the installation on a Linux desktop, run `carbon-browser --self-test`. It opens an isolated test window and a temporary local web page. It checks navigation, JavaScript, form validation, DevTools, preferences, bookmarks, history, zoom, find, mute and ten tabs. The test also runs under a virtual display using `dbus-run-session -- xvfb-run -a carbon-browser --self-test`.

## Run on Windows

**Installed:** run `dist\Installer.exe` and open **Carbon Compatibility** from Start. The installer is unsigned, needs Windows 10 or later on x64 with the WebView2 Runtime, and is removed through **Settings → Apps**.

**From source:** build first (see below), then double-click a launcher.

| Launcher | What runs |
|---|---|
| `Open Carbon Compatibility.cmd` | WebView2 build. Best for YouTube and modern sites |
| `Open Carbon Work.cmd` | Same, with a separate Work profile |
| `Open Carbon.cmd` | Servo build. YouTube playback does not work |

For another profile, set `CARBON_PROFILE` (1–32 letters, digits, `-` or `_`) before launching:

```powershell
$env:CARBON_PROFILE = "study"
& ".\Open Carbon Compatibility.cmd"
Remove-Item Env:CARBON_PROFILE
```

## Build from source

The WebView2 build needs Rust MSVC, the Visual Studio C++ build tools, the Windows SDK and the WebView2 Runtime.

```powershell
cargo build --release --locked --manifest-path compatibility/Cargo.toml
```

The Servo build also needs [Servo's Windows prerequisites](https://book.servo.org/building/windows.html) and [GStreamer](https://gstreamer.freedesktop.org/download/). A fresh build can take over half an hour.

```powershell
cargo build --locked --manifest-path desktop/Cargo.toml
```

`tools/desktop-env.ps1` loads a private toolchain kept in `.local/`, which is not in Git. Only use it on a machine that has that folder. `Open Carbon.cmd` also expects GStreamer 1.28.10 in `.local\gst`:

```powershell
. .\tools\desktop-env.ps1
uv pip install --target .local/gst --no-deps gstreamer-libs==1.28.10 gstreamer-plugins==1.28.10 gstreamer-cli==1.28.10 gstreamer-ext-runtime==1.28.10 gstreamer-plugins-libs==1.28.10
.\tools\media-imports.ps1
```

### Windows installer

Build Compatibility once to fill the Cargo cache, install Python 3.11+ and Inno Setup 6, then run:

```powershell
.\tools\build-installer.ps1 -Compiler "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
```

This builds the portable ZIP, verifies it and creates `dist\Installer.exe`. See [release checks](docs/release.md) for what remains before distribution.

## Test

```sh
cargo test --locked --manifest-path core/Cargo.toml          # shared logic, any OS
cargo run --locked --manifest-path linux/Cargo.toml -- --self-test   # needs a display
```

On Windows, the engine tests open real windows and start local servers:

```powershell
$env:CARBON_LOCAL_TEST = "1"
cargo test --locked --manifest-path compatibility/Cargo.toml -- --include-ignored --nocapture
Remove-Item Env:CARBON_LOCAL_TEST
cargo test --locked --manifest-path desktop/Cargo.toml -- --include-ignored --nocapture
```

Without `CARBON_LOCAL_TEST`, the ignored Compatibility test visits public sites and plays a muted YouTube video.

From Linux you can type-check the WebView2 build without a Windows machine:

```sh
rustup target add x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc --manifest-path compatibility/Cargo.toml
```

For manual checks, run `python tools/browser-check.py` and open `http://127.0.0.1:8766/` (forms, downloads, permissions) or `/media` (video and audio).

## Benchmark

Windows only, with both builds present:

```powershell
. .\tools\desktop-env.ps1
uv pip install --python (Get-Command python).Source --target .local/bench-tools psutil==7.2.2 comtypes==1.5.0
python tools/benchmark.py --output .local/results.json
```

Use `--engine compat` or `--engine servo` for one build, `--seconds 30` for longer samples and `--accessibility-only` for the UI Automation check.

## Using Carbon

The address bar takes websites or searches. Local addresses such as `localhost:5173` default to HTTP, everything else to HTTPS.

| Address | Page |
|---|---|
| `carbon://settings` | Search engine, startup behaviour, colour, sidebar and new tab options |
| `carbon://privacy` | What is stored and how to delete it |
| `carbon://terms` | Terms of use |
| `carbon://about` | Engines and shortcuts |

![Carbon settings](docs/settings.png)

### Keyboard shortcuts

| Shortcut | Action |
|---|---|
| Ctrl + L, Alt + D or F6 | Address bar |
| Ctrl + T / Ctrl + W | New tab / close tab |
| Ctrl + Shift + T | Reopen a closed tab |
| Ctrl + Tab / Ctrl + Shift + Tab | Next / previous tab |
| Ctrl + 1–8 / Ctrl + 9 | Pick a tab / last tab |
| Ctrl + Shift + A | Search open tabs |
| Ctrl + Shift + K | Duplicate tab |
| Ctrl + Shift + Page Up / Page Down | Move tab |
| Alt + Left / Right / Home | Back / forward / home |
| Ctrl + R or F5 | Reload |
| Ctrl + D | Bookmark |
| Ctrl + B / Ctrl + H / Ctrl + J | Bookmarks / history / downloads |
| Ctrl + F, F3 / Shift + F3 | Find, next / previous match |
| Ctrl + S / Ctrl + P | Save / print (print not in Servo) |
| Ctrl + plus / minus / 0 | Zoom |
| F11 / Esc | Enter / leave fullscreen |
| Ctrl + M | Mute tab |
| Ctrl + Shift + M | Unload background tabs to free memory |
| Ctrl + Shift + B | Toggle sidebar labels |
| Ctrl + Shift + O | Open the page in your default browser |
| Ctrl + Shift + Delete | Clear browsing data |
| F12 or Ctrl + Shift + I | Carbon DevTools |
| Ctrl + Shift + C / Ctrl + Shift + J | Elements / Console |
| Shift + F12 | Engine's own developer tools |
| Ctrl + , | Settings |

Unloading tabs discards unsaved edits, page history, scroll position and playback in those tabs.

### Carbon DevTools

Press **F12** to inspect the current page. Carbon docks the panel below the page on Windows and on the right on Linux. Elements and Styles accept CSS selectors. Network lists resources recorded by the page. Timing, Media and Console are also available. Only run Console code you understand.

Choose **Reports** and pick one of 122 checks in 12 groups. Type a filter in the panel and press **Enter** to narrow the results. Use **Run** after the page changes. For example, to investigate a page that stutters, compare **Network → Slowest resources**, **Motion → Active animations** and **Layout → Transformed elements**.

| Group | Examples |
|---|---|
| Document | Heading outline, duplicate IDs, shadow hosts |
| Metadata | Canonical URLs, social cards, language alternates |
| Links | Broken fragment targets, frames, external hosts |
| Accessibility | Missing alternatives, unlabelled fields, skipped headings |
| Forms | Submit methods, upload constraints, detached labels |
| Images | Failed images, oversized sources, canvas dimensions |
| Layout | Overflow, grids, sticky elements, stacking indices |
| Design | Fonts, text colors, shadows, line heights |
| Network | Transfer sizes, repeated paths, compression, server timing |
| Loading | Navigation phases, paint milestones, scripts |
| Motion | Paused animations, infinite loops, animated properties |
| Media | Buffered ranges, subtitles, codec support |

These reports are snapshots of the main document. Each DOM query samples up to 5,000 matching elements. Network reports sample the most recent 3,000 available resource entries. Each result shows up to 150 rows and 24,000 characters. Sites can influence the results. JavaScript animation loops may be invisible to the Web Animations API, and cross-origin resource sizes can be unavailable.

For breakpoints, live request logging and interactive DOM editing, use **Shift + F12** or the engine tools entry under **Reports** in Compatibility and Linux. This opens the installed WebView2 developer tools or WebKit Web Inspector. Servo has the Carbon panel only.

The new tab page draws its Alpine dusk background directly from inline SVG. There is no canvas initialization, animation loop or wallpaper download. Choose **Match browser** or **Midnight** in `carbon://settings` for a solid background.

## Your data

| Build | Location |
|---|---|
| Compatibility | `%LOCALAPPDATA%\CarbonCompatibility` |
| Servo | `%LOCALAPPDATA%\Carbon` |
| Linux | `$XDG_DATA_HOME/carbon` (usually `~/.local/share/carbon`) |

Named profiles live under `profiles/profile-<name>` in that folder. Bookmarks, history (up to 200 addresses) and the open tabs in `session.txt` are **plain text**. Addresses can contain private search terms.

**Clear history** removes the visit list and closed tabs. It keeps cookies, site data, bookmarks and open tabs. **Clear data** (Ctrl + Shift + Delete) also removes engine website data in the Compatibility build.

## Known limits

- **Servo:** no MediaSource, so adaptive streaming sites such as YouTube fail. Downloads are fetched again with Windows curl without cookies, so signed-in downloads may fail. Permission requests are declined.
- **Linux:** an early preview with less manual testing than the Windows builds.
- No extensions or automatic updates.
