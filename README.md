# Carbon Native

Carbon Native is the only supported build in this repository. It is a Windows x64 browser with a Rust interface, Microsoft Edge WebView2 for websites and Servo as the alternative renderer.

## Run the browser

After building, double-click **Open Carbon Native.cmd**. To install it, close Carbon Native and run **dist/native/Installer.exe**. The preview is unsigned. Avoid sensitive logins.

## Build from source

Follow the [Windows toolchain instructions](native/README.md#build-on-windows) first. Run these commands in PowerShell from this directory.

```powershell
python -B native/prepare.py --build
python -B native/test_prepare.py
python -B native/installer.py
```

The [Native guide](native/README.md) covers keyboard shortcuts, profile storage, engine switching, testing, and third-party licenses. The download website is a separate project. Packaging also updates its public installer and checksum when a sibling website project named carbon-website is present.
