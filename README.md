# Carbon Native

Carbon Native is the only supported build in this repository. It is a browser with a Rust interface that shows websites in the system's own web view: Microsoft Edge WebView2 on Windows, WebKitGTK on Linux and WKWebView on macOS. Servo is the alternative renderer. The [releases](https://github.com/YourLocalJesus-dev/carbon/releases) have packages for Windows x64, Linux x64 and Macs with Apple silicon.

The [Rust workspace](native/browser/) is included in this repository. Building Carbon does not clone another browser. See the [source and license notices](docs/notices/SOURCE.txt) for its origins.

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

The [Native guide](native/README.md) covers keyboard shortcuts, profile storage, engine switching, testing, and third-party licenses. The download website is a separate project. Packaging also updates its public installer and checksum when a sibling website project named carbon-website is present.
