"""Collect native dependency notices for Carbon installers."""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-msvc"
NOT_SHIPPED = {"python", "build", "testing", "tools", "tests", "test"}

def run(*command):
    return subprocess.run(
        command, cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf-8"
    ).stdout


def native_licenses(target=TARGET):
    """License files inside the packages for C and C++ code, which cargo-about does not look for."""
    metadata = json.loads(
        run("cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target)
    )
    used = {node["id"] for node in metadata["resolve"]["nodes"]}
    sections = []
    for package in sorted(metadata["packages"], key=lambda package: package["name"]):
        if package["id"] not in used or not package.get("links"):
            continue
        folder = Path(package["manifest_path"]).parent
        for path in sorted(folder.rglob("*")):
            inside = path.relative_to(folder)
            if (
                path.is_file()
                and re.match(r"(licen[cs]e|copying|notice)\b", path.name, re.I)
                and len(inside.parts) > 1
                and not NOT_SHIPPED.intersection(inside.parts)
            ):
                text = path.read_text(encoding="utf-8", errors="replace").strip()
                title = f"{package['name']} {package['version']}: {inside.as_posix()}"
                sections.append(f"{'=' * 80}\n{title}\n\n{text}\n")
    has_spidermonkey = any(
        package["id"] in used and package["name"] == "mozjs_sys" for package in metadata["packages"]
    )
    if has_spidermonkey and not any(
        section.split("\n")[1].startswith("mozjs_sys ") for section in sections
    ):
        sys.exit("found no licenses for SpiderMonkey, so its layout must have changed")
    return "\n".join(sections)
