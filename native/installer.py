"""Build Carbon Native's Windows installer from local sources."""
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys

import prepare

BASE = prepare.SOURCE
RELEASE = prepare.TARGET / "release"
DIST = prepare.ROOT / "dist/native"
LOCAL = prepare.ROOT / ".local"


def notices(target="x86_64-pc-windows-msvc"):
    LOCAL.mkdir(parents=True, exist_ok=True)
    os.environ.update(prepare.build_environment(False))
    packaging = runpy.run_path(str(BASE / "packaging/package.py"))
    report = LOCAL / "cargo-licenses.txt"
    subprocess.run(["cargo", "about", "generate", "--fail", "--target", target, "-o", str(report),
                    "-c", "packaging/about.toml", "packaging/about.hbs"], cwd=BASE, check=True)
    licenses = report.read_text("utf8")
    native = packaging["native_licenses"](target)
    dest = RELEASE / "notices"
    dest.mkdir(parents=True, exist_ok=True)
    (dest / "THIRD-PARTY-LICENSES.txt").write_text(licenses + "\n" + native, encoding="utf8")
    (dest / "revision.txt").write_text(prepare.VERSION + "\n", encoding="ascii")


def main():
    if "--notices" in sys.argv:
        notices()
        return
    subprocess.run([sys.executable, "-B", str(prepare.HERE / "prepare.py"), "--build"], check=True)
    if "--reuse-notices" not in sys.argv:
        notices()
    if (RELEASE / "notices/revision.txt").read_text().strip() != prepare.VERSION:
        raise SystemExit("Regenerate notices for the current source revision.")
    compiler = LOCAL / "installer/inno/tools/ISCC.exe"
    if not compiler.exists():
        compiler = shutil.which("ISCC")
    if not compiler:
        raise SystemExit("Install Inno Setup 6 and put ISCC.exe on PATH.")
    DIST.mkdir(parents=True, exist_ok=True)
    numbers = ".".join(re.findall(r"\d+", prepare.VERSION))
    subprocess.run([str(compiler), f"/DVersion={prepare.VERSION}", f"/DNumbers={numbers}",
                    str(prepare.HERE / "installer.iss")], check=True)
    setup = DIST / "Installer.exe"
    checksum = hashlib.sha256(setup.read_bytes()).hexdigest()
    (DIST / "Installer.exe.sha256").write_text(f"{checksum}  Installer.exe\n", encoding="ascii")
    site = prepare.ROOT.parent / "website/public"
    if "--no-site" not in sys.argv and site.is_dir() and (site.parent / "package.json").is_file() and json.loads(
        (site.parent / "package.json").read_text("utf8")
    ).get("name") == "carbon-website":
        shutil.copy2(setup, site)
        shutil.copy2(DIST / "Installer.exe.sha256", site)
    print(setup, checksum)


if __name__ == "__main__":
    main()
