# Carbon Native

Carbon Native is the only supported build in this repository. It is a browser with a Rust interface that shows websites in the system's own web view: Microsoft Edge WebView2 on Windows, WebKitGTK on Linux and WKWebView on macOS. Servo is the alternative renderer. The [releases](https://github.com/YourLocalJesus-dev/carbon/releases) have packages for Windows x64, Linux x64 and Macs with Apple silicon.

The [Rust workspace](native/browser/) is included in this repository. Building Carbon does not clone another browser. See the [source and license notices](docs/notices/SOURCE.txt) for its origins.

## Preview 8 for Windows

Build the Windows version below and open **Open Carbon Native.cmd**. Run **dist/native/Installer.exe** if you also want it installed. Check the setup version for **0.1.0-preview.8**. Preview 7 does not include the new Settings and Bookmarks pages.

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
