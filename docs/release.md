# Windows preview checks

## Build and verify

The portable artifact targets Windows x64 with WebView2 installed. It contains the Compatibility executable, a short getting-started guide, a Windows dependency inventory and third-party notices. Keep the full extracted folder together. The executable shares profile data with the Compatibility launcher. The ZIP does not include personal files, the build toolchain, Servo or a WebView2 runtime installer.

Use the [Windows build setup](../README.md#rebuild-carbon) first. With a system Rust installation, build Compatibility online once to populate Cargo's cache. Run these commands from the repository root in PowerShell with Python 3.11 or later.

~~~powershell
python tools/package-preview.py
python tools/package-preview.py --verify-only
Get-FileHash .\dist\Carbon-Compatibility-windows-x64-preview.zip -Algorithm SHA256
~~~

The packager builds the locked release offline. It checks for the expected executable format and built-in pages, gathers Cargo metadata for the Windows target, and checks the Microsoft loader against the version used to prepare the notices. It writes only the four named files to the archive and validates file hashes after packing. The companion SHA-256 file can detect a mismatch. It does not establish the publisher's identity.

The packager remaps the project root, user folder and Cargo cache paths during compilation. It rejects the preview if checks still find local Windows user paths.

The notices in the notices subdirectory come from the [webview2-rs repository](https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE) and [Microsoft.Web.WebView2 1.0.3800.47](https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47). The x64 static loader matched the one included by the pinned Rust bindings. Other notices are collected from the corresponding local Cargo packages. Review the inventory and notices when dependencies change.

## Local acceptance test

After the [benchmark setup](../README.md#cpu-and-memory-benchmark), run the following command. It verifies and extracts the archive, starts its executable in a new temporary profile, opens a local fixture, checks Windows accessibility names and keyboard focus, then opens and closes the native Elements panel. Leave the keyboard idle during the check.

~~~powershell
python tools/benchmark.py --preview --accessibility-only --output .local/preview-ui.json
~~~

For a manual test, extract the ZIP into a folder with spaces in its path. Follow [START-HERE](portable.txt) to use a separate profile. Confirm search preferences survive restart, that an ordinary tab can open the dock, and that the Terms and Privacy pages open offline. Close the browser before removing the extracted folder. Verify the existing user profile still opens from its original launcher.

## Local results

Both builds passed their local suites, including 12 Compatibility checks and 13 Servo checks. The extracted Compatibility preview loaded a local page on the development PC, passed the Windows accessibility and keyboard checks, and opened and closed the native dock. The [benchmark results](phase-10-results.json) cover both launchers. Only the Compatibility executable is in the ZIP.

## Before public distribution

- Repeat installation, removal, startup and recovery on clean Windows machines with and without WebView2 present. Check the missing-runtime message and standard-user behavior.
- Check keyboard access, a physical screen reader, contrast themes, scaled displays, battery use, high-DPI docking and real media playback.
- Review profile isolation, permissions, downloads, runtime versions, engine updates and the update process. Rehearse rollback without losing profile data.
- Review dependency notices, licensing, privacy wording and terms for the intended distribution. Confirm the publisher and support contact.
- Sign and timestamp the final binary with the publisher's own certificate, verify its signature, and regenerate the package and checksums. This preview is unsigned.
- Package and verify Servo separately with the correct media runtime and notices. The Compatibility ZIP cannot substitute for a Servo distribution.

The local smoke test does not cover a clean Windows installation, signing, automatic updates or a full release review.
