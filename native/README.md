# Carbon Native

This experimental edition uses a Rust browser shell, a modified Servo engine and a separate JavaScript engine. It has its own tabs, site tiles, filter lists, history and settings. Existing Carbon profiles and the WebView2 DevTools panel are separate. Use test pages and avoid private data, passwords and financial sites.

## Install on Windows

Open `dist/native/Installer.exe` on the machine where you built it. The installer includes the optimized x64 browser, filter lists, licenses and modified SVG source. You do not need Rust or Python to run the installed copy. Close Carbon Native first. Launch **Carbon Native** from Start after installation. Use Windows Settings → Apps → Installed apps to uninstall. Your browsing profile stays in place.

The installer is unsigned and Windows may show a publisher warning. Check the SHA-256 against `Installer.exe.sha256` before sharing the file. The separate `dist/Installer.exe` installs Carbon Compatibility.

## WebGL on Windows

Open `https://techfoundry.in/` in a regular window. Carbon Native uses the installed Microsoft Edge WebView2 Runtime for this site and its subdomains. This is the same runtime used by Carbon Compatibility. It draws the entire page inside the native tab. The GPU and driver can affect visual results.

Press **Ctrl+Shift+E** on an HTTP or HTTPS page to reload it with the other engine. Save unsent forms first. Switching resets the tab's back stack. Links within a WebView2 page stay in WebView2. Entering a new address selects the engine again. Private windows stay on Servo. If WebView2 cannot start, the tab falls back to Servo.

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
./native/tests/installer.ps1 -YouTube -TechFoundry
```

The test installs a temporary copy and verifies the files, launch, YouTube home page, muted playback and uninstall. It skips installation if Carbon Native is already installed. The watch test loads a temporary extension only in its own test profile to read the video time, dimensions and playback state. Logs and memory samples stay under `.local/native-smoke`. Consent screens, network issues and regional playback restrictions can affect the live checks.

The optional `-TechFoundry` check requires Node.js 22.4 or newer and the WebView2 Runtime. It uses a temporary profile with a loopback debugging port to count real site WebGL draws and save screenshots before and after wheel input under `.local/techfoundry-*`. Run the commands from the repository root. Normal launches don't enable the debugging port.

## Maintaining the fork

The preparation script fetches [Sanderling at a pinned revision](https://github.com/sanderlingbrowser/sanderling/tree/e58fa355d0a5ce4626c8d88d5cbb0685f9652806) into the ignored `.local/upstream` folder. Edit the tracked files in `native/` to change future builds. The script stops if applying an overlay would overwrite an unknown local source edit. Keep the original license and copyright notices in place.

The shell uses the MIT license, the JavaScript engine uses BSD-3-Clause and the Servo components use MPL-2.0. The vendored libraries and filter lists have separate notices. The native installer includes the modified MPL-covered source and links to the pinned base. Review the notices and source availability before public distribution.
