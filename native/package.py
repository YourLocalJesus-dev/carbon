"""Package Carbon Native for Linux or macOS from a finished release build.

    python3 -B native/prepare.py --build
    python3 -B native/package.py

Needs cargo-about 0.9.3 on PATH, and dpkg-deb on Linux. Writes to dist/native. A program does not
start with an older glibc than the one it was linked with, so build the Linux packages on Ubuntu
22.04. installer.py makes the installer for Windows.
"""
import hashlib
import os
from pathlib import Path
import plistlib
import re
import shutil
import struct
import subprocess
import sys
import tarfile

import installer
import prepare

VERSION = prepare.VERSION
PROGRAM = "carbon-native"
RELEASE, DIST = installer.RELEASE, installer.DIST
WORK = prepare.ROOT / ".local/package"

SUMMARY = "Web browser that shows sites in the system's web view (preview)"
# What the program links to, and the packages that have it. A library that is not in here stops
# the script, so that the package forgets none.
LIBRARIES = {
    "ld-linux-x86-64.so.2": "libc6", "libc.so.6": "libc6", "libm.so.6": "libc6",
    "libdl.so.2": "libc6", "libpthread.so.0": "libc6",
    "libgcc_s.so.1": "libgcc-s1", "libstdc++.so.6": "libstdc++6", "libz.so.1": "zlib1g",
    "libfontconfig.so.1": "libfontconfig1", "libfreetype.so.6": "libfreetype6",
    "libwebkit2gtk-4.1.so.0": "libwebkit2gtk-4.1-0",
    "libjavascriptcoregtk-4.1.so.0": "libjavascriptcoregtk-4.1-0",
    "libsoup-3.0.so.0": "libsoup-3.0-0", "libcairo.so.2": "libcairo2",
    "libcairo-gobject.so.2": "libcairo-gobject2",
    "libpango-1.0.so.0": "libpango-1.0-0", "libharfbuzz.so.0": "libharfbuzz0b",
    # Newer releases call these by another name, which provides the old one.
    "libgtk-3.so.0": "libgtk-3-0", "libgdk-3.so.0": "libgtk-3-0",
    "libatk-1.0.so.0": "libatk1.0-0", "libgdk_pixbuf-2.0.so.0": "libgdk-pixbuf-2.0-0",
    "libgobject-2.0.so.0": "libglib2.0-0", "libglib-2.0.so.0": "libglib2.0-0",
    "libgio-2.0.so.0": "libglib2.0-0",
}
# What it opens while it runs. The plugins of GStreamer play video in WebKitGTK.
OPENED = [
    "libegl1", "libgl1", "libwayland-client0", "libwayland-egl1", "libwayland-cursor0", "libx11-6",
    "libx11-xcb1", "libxcursor1", "libxi6", "libxkbcommon0", "libxkbcommon-x11-0",
    "gstreamer1.0-plugins-good", "gstreamer1.0-plugins-bad", "gstreamer1.0-libav",
    "ca-certificates", "xdg-utils",
]
RECOMMENDED = ["gstreamer1.0-gl", "mesa-vulkan-drivers", "xdg-desktop-portal"]


def pictures():
    """The sizes and PNG files in the icon for Windows, so that there is one source."""
    data = (prepare.HERE / "carbon.ico").read_bytes()
    for index in range(struct.unpack_from("<3H", data)[2]):
        width, *_, size, offset = struct.unpack_from("<4B2H2I", data, 6 + 16 * index)
        yield width or 256, data[offset:offset + size]


def files(folder):
    """What every package has: the lists and licenses that belong next to the program."""
    for name in "lists", "notices":
        shutil.copytree(RELEASE / name, folder / name)


def linked(program):
    found = subprocess.run(["readelf", "--dynamic", "--version-info", "--wide", program], check=True,
                           capture_output=True, text=True).stdout
    names = set(re.findall(r"\(NEEDED\).*\[(.+)\]", found))
    if unknown := names - set(LIBRARIES):
        raise SystemExit(f"The program links to {sorted(unknown)}, which LIBRARIES does not name.")
    glibc = max(tuple(map(int, number.split("."))) for number in re.findall(r"\bGLIBC_([\d.]+)", found))
    return names, ".".join(map(str, glibc))


def linux():
    names, glibc = linked(RELEASE / PROGRAM)
    root = WORK / "root"
    program = root / "usr/lib" / PROGRAM
    files(program)
    shutil.copy(RELEASE / PROGRAM, program)
    (program / PROGRAM).chmod(0o755)
    share = root / "usr/share"
    for size, picture in pictures():
        icon = share / f"icons/hicolor/{size}x{size}/apps/{PROGRAM}.png"
        icon.parent.mkdir(parents=True)
        icon.write_bytes(picture)
    (share / "applications").mkdir()
    shutil.copy(prepare.HERE / f"linux/{PROGRAM}.desktop", share / "applications")

    # For any distribution: the same files, and a script that puts them in the home folder.
    name = f"{PROGRAM}-{VERSION}-linux-x64"
    archive = DIST / f"{name}.tar.xz"

    def owned_by_nobody(entry):
        entry.uid = entry.gid = 0
        entry.uname = entry.gname = "root"
        return entry
    # Python's own compression would use one core.
    with open(archive, "wb") as file, subprocess.Popen(
        ["xz", "--threads=0"], stdin=subprocess.PIPE, stdout=file
    ) as xz:
        with tarfile.open(fileobj=xz.stdin, mode="w|") as output:
            output.add(program, name, filter=owned_by_nobody)
            output.add(share, f"{name}/share", filter=owned_by_nobody)
            output.add(prepare.HERE / "linux/install.sh", f"{name}/install.sh", filter=owned_by_nobody)
        xz.stdin.close()
        if xz.wait():
            raise SystemExit("xz failed")

    documents = share / "doc" / PROGRAM
    documents.mkdir(parents=True)
    shutil.copy(program / "notices/LICENSE", documents / "copyright")
    (root / "usr/bin").mkdir()
    (root / "usr/bin" / PROGRAM).symlink_to(f"../lib/{PROGRAM}/{PROGRAM}")
    size = sum(path.stat().st_size for path in root.rglob("*") if path.is_file())
    depends = sorted({LIBRARIES[name] for name in names} - {"libc6"})
    (root / "DEBIAN").mkdir()
    # A preview is older than the version it is for.
    (root / "DEBIAN/control").write_text(
        f"Package: {PROGRAM}\nVersion: {VERSION.replace('-', '~', 1)}\nArchitecture: amd64\n"
        "Section: web\nPriority: optional\nMaintainer: Carbon Native <noreply@github.com>\n"
        f"Installed-Size: {size // 1024}\n"
        f"Depends: {', '.join([f'libc6 (>= {glibc})', *depends, *OPENED])}\n"
        f"Recommends: {', '.join(RECOMMENDED)}\nProvides: www-browser\nDescription: {SUMMARY}\n"
        " Avoid banking, passwords and other sensitive browsing in this preview.\n", encoding="utf8")
    package = DIST / f"{PROGRAM}_{VERSION}_amd64.deb"
    subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "--build", root, package], check=True)
    return [archive, package]


def macos():
    app = WORK / "image/Carbon Native.app"
    resources = app / "Contents/Resources"
    program = app / "Contents/MacOS" / PROGRAM
    program.parent.mkdir(parents=True)
    shutil.copy(RELEASE / PROGRAM, program)
    needs = subprocess.run(["otool", "-L", program], check=True, capture_output=True, text=True)
    for line in needs.stdout.splitlines()[1:]:
        if not line.strip().startswith(("/usr/lib/", "/System/Library/")):
            raise SystemExit(f"The program needs {line.strip()}, which is not part of macOS.")
    files(resources)
    kinds = {128: b"ic07", 256: b"ic08"}
    icons = b"".join(kinds[size] + struct.pack(">I", len(picture) + 8) + picture
                     for size, picture in pictures() if size in kinds)
    (resources / "carbon.icns").write_bytes(b"icns" + struct.pack(">I", len(icons) + 8) + icons)
    ask = "A website asks for it. Carbon Native itself does not use it."
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps({
        "CFBundleDevelopmentRegion": "en",
        "CFBundleName": "Carbon Native",
        "CFBundleDisplayName": "Carbon Native",
        "CFBundleExecutable": PROGRAM,
        "CFBundleIdentifier": "io.github.yourlocaljesus-dev.carbon-native",
        "CFBundleIconFile": "carbon",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundlePackageType": "APPL",
        # Apple wants numbers here.
        "CFBundleShortVersionString": VERSION.split("-")[0],
        "CFBundleVersion": ".".join(re.findall(r"\d+", VERSION)[:4]),
        "LSApplicationCategoryType": "public.app-category.productivity",
        "LSMinimumSystemVersion": "12.0",
        "NSHighResolutionCapable": True,
        "NSPrincipalClass": "NSApplication",
        "NSSupportsAutomaticGraphicsSwitching": True,
        # Without this, WKWebView refuses every page that is not encrypted.
        "NSAppTransportSecurity": {"NSAllowsArbitraryLoads": True},
        # Without these, macOS ends the program when a website asks.
        "NSCameraUsageDescription": ask,
        "NSMicrophoneUsageDescription": ask,
        "NSLocationWhenInUseUsageDescription": ask,
        "NSLocalNetworkUsageDescription": "Opens pages of devices in your network when you ask for them.",
        "CFBundleURLTypes": [{"CFBundleURLName": "Web address", "CFBundleTypeRole": "Viewer",
                              "CFBundleURLSchemes": ["http", "https"]}],
    }))
    entitlements = WORK / "entitlements.plist"
    # Servo's JavaScript engine writes machine code while it runs.
    entitlements.write_bytes(plistlib.dumps({
        "com.apple.security.cs.allow-jit": True,
        "com.apple.security.device.camera": True,
        "com.apple.security.device.audio-input": True,
    }))
    # Signed by nobody: Macs with Apple silicon start nothing that has no signature at all.
    subprocess.run(["codesign", "--force", "--options", "runtime", "--timestamp=none", "--sign", "-",
                    "--entitlements", entitlements, app], check=True)
    subprocess.run(["codesign", "--verify", "--strict", app], check=True)
    (WORK / "image/Applications").symlink_to("/Applications")
    image = DIST / f"{PROGRAM}-{VERSION}-macos-arm64.dmg"
    subprocess.run(["hdiutil", "create", "-quiet", "-ov", "-fs", "HFS+", "-format", "UDZO",
                    "-volname", "Carbon Native", "-srcfolder", WORK / "image", image], check=True)
    return [image]


def main():
    if sys.platform not in ("linux", "darwin"):
        raise SystemExit("Use installer.py on Windows.")
    installer.notices("aarch64-apple-darwin" if sys.platform == "darwin" else "x86_64-unknown-linux-gnu")
    shutil.rmtree(WORK, ignore_errors=True)
    WORK.mkdir(parents=True)
    DIST.mkdir(parents=True, exist_ok=True)
    for package in macos() if sys.platform == "darwin" else linux():
        os.chmod(package, 0o644)
        checksum = hashlib.sha256(package.read_bytes()).hexdigest()
        Path(f"{package}.sha256").write_text(f"{checksum}  {package.name}\n", encoding="ascii")
        print(package, checksum)


if __name__ == "__main__":
    main()
