# Carbon Native

Carbon Native is the only supported build in this repository. It is a browser with a Rust interface that shows websites in the system's own web view: Microsoft Edge WebView2 on Windows, WebKitGTK on Linux and WKWebView on macOS. Servo is the alternative renderer. The [releases](https://github.com/YourLocalJesus-dev/carbon/releases) have packages for Windows x64, Linux x64 and Macs with Apple silicon.

The [Rust workspace](native/browser/) is included in this repository. Building Carbon does not clone another browser. See the [source and license notices](docs/notices/SOURCE.txt).

## Preview 9 for Windows

This is a development build. [Build from source](#build-from-source), then double-click **Open Carbon Native.cmd**. The Preview 8 installer does not include Task Manager.

Press **Shift+Esc**, choose **Task manager** from the browser menu or enter `carbon://task-manager`. The window shows this browser window’s tabs and a separate list of Carbon and WebView2 processes. Select a tab and choose **Switch to tab** or **Close tab**. Save unfinished work before closing a tab.

CPU is measured per logical core, so a process can exceed 100%. Private RAM is memory currently resident for that process alone. Commit also includes private memory that may be offloaded. Shared renderers mean one process can serve multiple tabs. A dash indicates an unavailable reading. The counters stop sampling when you minimize or close Task Manager.

With **Settings → Background tabs → Automatic**, a YouTube watch link opened in the background with WebView2 waits for selection before loading. Carbon checks a hidden watch page after 12 seconds and asks WebView2 to suspend an idle player in place. Playing video, picture-in-picture and active media streams skip this early suspension. Choose an explicit timer or **Never** to opt out of early checks and queueing. See the [Windows tests](native/README.md#preview-9-checks-on-windows).

## Native pages

| Shortcut | Page | What to do |
|---|---|---|
| Ctrl+, | `carbon://settings` | Change the search engine, web engine, background tab timer, tab layout and other preferences |
| Ctrl+Shift+O | `carbon://bookmarks` | Find a saved page by title, address or folder. Click to open it or choose Edit to move, rename or remove it. Ctrl+D saves the current website. |
| Ctrl+H | `carbon://history` | Search recent visits by title or URL, reopen a page, remove a URL or manage history |
| Ctrl+J | `carbon://downloads` | Check downloads from this session, cancel a transfer or select a completed file to show it in Explorer |
| Ctrl+F | Any of these pages | Focus search. Escape clears the query. Page Up and Page Down move through results. |

These tabs use Carbon’s Rust drawing code. No website, WebView2 controller or Servo document is created for them. History reads one page at a time from local SQLite storage and groups repeated visits by URL. Removing a download entry leaves the file on disk. Windows continues to handle WebView2 download prompts and file selection.

WebView2 remains the Windows default for ordinary sites. To try Servo for new sites, open **Settings** and select **Default web engine**. Select it again to switch back. Servo is experimental and some websites may fail to load or play video. **Ctrl+Shift+E** reloads just the current site in the other engine. Save forms before switching.

On Windows, minimizing Carbon pauses animations in the active Servo view. Fullscreen also clears pending toolbar updates. When several startup pages are configured, Carbon loads the first and waits until you select each remaining tab. **Background tabs** controls when Carbon can release idle pages. Returning to a released page reloads it. See the [Windows test instructions and measurements](native/README.md#preview-8-checks-on-windows).

## Install

| System | File | How |
|---|---|---|
| Windows 10 and later | `Installer.exe` | Open it |
| Ubuntu 22.04, Debian 12 and later | `.deb` | `sudo apt install ./FILE.deb` |
| Other Linux | `.tar.xz` | Unpack it and run `./install.sh`. Needs WebKitGTK 4.1, and GStreamer's good, bad and libav plugins for video |
| macOS 12 and later, Apple silicon | `.dmg` | Drag it to Applications. The first time, allow it in System Settings → Privacy & Security |

Nothing is signed by a publisher yet, so Windows and macOS warn about it. Compare the SHA-256 with the file next to the download.

## Run a local build

After building, double-click **Open Carbon Native.cmd**. To install it, close Carbon Native and run **dist/native/Installer.exe**. The preview is unsigned. Avoid sensitive logins.

## Build from source

On Linux, follow [Build on Linux](native/README.md#build-on-linux).

Follow the [Windows toolchain instructions](native/README.md#build-on-windows) first. Run these commands in PowerShell from this directory.

```powershell
python -B native/prepare.py --build
python -B native/test_prepare.py
python -B native/installer.py
```

The [Native guide](native/README.md) covers keyboard shortcuts, profile storage, engine switching, testing, and third-party licenses. The download website is a separate project. Use `python -B native/installer.py --no-site` to keep packaging local. Without this flag the script also copies the installer and checksum into a sibling website project named carbon-website when present.
