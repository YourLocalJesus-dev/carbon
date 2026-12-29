# Carbon Native

Carbon Native is the only supported build in this repository. It is a browser with a Rust interface that shows websites in the system's own web view: Microsoft Edge WebView2 on Windows, WebKitGTK on Linux and WKWebView on macOS. Servo is the alternative renderer. The installer is for Windows x64. Linux builds from source, and the macOS version has not been run yet.

## Run the browser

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
