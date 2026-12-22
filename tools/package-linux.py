"""Build a Debian package without requiring Linux tooling on the build host."""
from hashlib import sha256
from io import BytesIO
from pathlib import Path
import tarfile
import os
import subprocess

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
CONTROL = b"""Package: carbon-browser
Version: 0.5.0~preview2
Architecture: amd64
Maintainer: Carbon contributors <carbon@localhost>
Depends: libwebkit2gtk-4.1-0 (>= 2.40), libgtk-3-0t64 | libgtk-3-0, libc6 (>= 2.35)
Section: web
Priority: optional
Description: Carbon browser for Linux (GTK preview)
"""
DESKTOP = b"""[Desktop Entry]
Type=Application
Name=Carbon Browser
Exec=/usr/bin/carbon-browser
Icon=web-browser
Categories=Network;WebBrowser;
Terminal=false
"""


def archive(files):
    result = BytesIO()
    with tarfile.open(fileobj=result, mode="w:xz", format=tarfile.GNU_FORMAT) as tar:
        directories = set()
        for name, (data, mode) in files.items():
            for parent in reversed(Path(name).parents):
                directory = parent.as_posix()
                if directory in directories:
                    continue
                directories.add(directory)
                entry = tarfile.TarInfo("." if directory == "." else "./" + directory)
                entry.type = tarfile.DIRTYPE
                entry.mode = 0o755
                tar.addfile(entry)
            entry = tarfile.TarInfo("./" + name)
            entry.size = len(data)
            entry.mode = mode
            tar.addfile(entry, BytesIO(data))
    with tarfile.open(fileobj=BytesIO(result.getvalue()), mode="r:xz") as tar:
        for name, (data, mode) in files.items():
            item = tar.getmember("./" + name)
            assert item.mode == mode and tar.extractfile(item).read() == data
    return result.getvalue()


def member(name, payload):
    header = f"{name:<16}{0:<12}{0:<6}{0:<6}{'100644':<8}{len(payload):<10}" + chr(96) + "\n"
    assert len(header) == 60
    return header.encode("ascii") + payload + (b"\n" if len(payload) % 2 else b"")


def build():
    target = "x86_64-unknown-linux-gnu"
    subprocess.run(["cargo", "build", "--release", "--locked", "--manifest-path",
                    "linux/Cargo.toml", "--target", target], cwd=ROOT, check=True)
    out = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "linux/target"))
    binary = (ROOT / out / target / "release/carbon-browser").read_bytes()
    if binary[:6] != b"\x7fELF\x02\x01" or binary[18:20] != b"\x3e\x00":
        raise ValueError("Expected an x86-64 ELF executable")
    for feature in (b"carbon://settings", b"getVideoPlaybackQuality", b"data-carbon-home"):
        if feature not in binary:
            raise ValueError(f"Missing {feature!r}")
    data = {
        "usr/bin/carbon-browser": (binary, 0o755),
        "usr/share/applications/carbon-browser.desktop": (DESKTOP, 0o644),
    }
    package = (b"!<arch>\n" + member("debian-binary", b"2.0\n")
               + member("control.tar.xz", archive({"control": (CONTROL, 0o644)}))
               + member("data.tar.xz", archive(data)))
    DIST.mkdir(exist_ok=True)
    path = DIST / "carbon-browser_amd64.deb"
    path.write_bytes(package)
    path.with_suffix(".deb.sha256").write_text(f"{sha256(package).hexdigest()}  {path.name}\n", "ascii")
    print(path)


if __name__ == "__main__":
    build()
