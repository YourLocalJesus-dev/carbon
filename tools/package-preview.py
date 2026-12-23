"""Build or verify an unsigned Windows x64 Carbon Compatibility preview."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
MANIFEST = ROOT / "compatibility/Cargo.toml"
NOTICES = ROOT / "docs/notices"
SDK_LIB_SHA = "89c6b872783b8f6c3cedbff618adb42082d455c615453ae10cfc753f1e8f25d8"
TARGET = "x86_64-pc-windows-msvc"
EXE = "carbon-compat.exe"
ARCHIVE = DIST / "Carbon-Compatibility-windows-x64-preview.zip"
FILES = {EXE, "START-HERE.txt", "THIRD-PARTY.txt", "components.json"}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def check_executable(data):
    if data[:2] != b"MZ":
        raise ValueError("Expected a Windows binary")
    pe = struct.unpack_from("<I", data, 60)[0]
    if data[pe:pe+6] != b"PE\0\0\x64\x86":
        raise ValueError("Expected a Windows x64 binary")
    for path in (str(Path.home()), str(ROOT), "C:\\Users\\"):
        for encoding in ("utf-8", "utf-16-le"):
            if path.encode(encoding).lower() in data.lower():
                raise ValueError("Local build path detected. Check the compiler path mapping.")
    for marker in [b"carbon://settings", b"carbon://privacy", b"carbon://terms", b"Carbon Console"]:
        if marker not in data:
            raise ValueError("Missing a Carbon feature: " + marker.decode())


def verify():
    expected = ARCHIVE.with_suffix(".zip.sha256").read_text("ascii").split()[0]
    if digest(ARCHIVE.read_bytes()) != expected:
        raise ValueError("Archive checksum mismatch")
    with zipfile.ZipFile(ARCHIVE) as archive:
        if len(archive.namelist()) != len(FILES) or set(archive.namelist()) != FILES or archive.testzip():
            raise ValueError("Unexpected archive contents")
        check_executable(archive.read(EXE))
        manifest = json.loads(archive.read("components.json"))
        if set(manifest["sha256"]) != FILES - {"components.json"}:
            raise ValueError("Incomplete file list")
        for name, sha in manifest["sha256"].items():
            if digest(archive.read(name)) != sha:
                raise ValueError("Checksum mismatch: " + name)
    print("Verified", ARCHIVE.name, expected)


def notices(packages):
    entries, texts = [], []
    for p in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if not p["source"]:
            if p["name"] not in ("carbon-compat", "carbon-core"):
                raise ValueError("Review new local component " + p["name"])
            continue
        folder = Path(p["manifest_path"]).parent
        label = p["name"] + " " + p["version"]
        if p["name"] in ("webview2-com", "webview2-com-macros", "webview2-com-sys"):
            files = [NOTICES / "webview2-rs-MIT.txt"]
            if p["name"] == "webview2-com-sys":
                lib = folder / "x64/WebView2LoaderStatic.lib"
                if digest(lib.read_bytes()) != SDK_LIB_SHA:
                    raise ValueError("Update Microsoft loader notices before packaging")
                files.extend(NOTICES / ("WebView2-1.0.3800.47-" + n) for n in ["LICENSE.txt", "NOTICE.txt"])
        else:
            files = sorted(f for f in folder.iterdir() if f.is_file() and
                           f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE")))
        if not files or not p["license"]:
            raise ValueError("Missing notices for " + label)
        entries.append({k: p[k] for k in ["name", "version", "license", "repository"]})
        texts.append(label + "   " + p["license"])
        for file in files:
            texts.append(file.name + "\n" + file.read_text(encoding="utf-8-sig"))
    return entries, "\n\n".join(texts).encode("utf-8")


def build():
    args = ["--locked", "--offline", "--manifest-path", str(MANIFEST)]
    # Cargo must produce the binary in this invocation. Never package a stale local executable.
    env = os.environ.copy()
    # Encoded flags preserve spaces in Windows user and project paths.
    paths = (Path.home(), ROOT, Path(env.get("CARGO_HOME", Path.home() / ".cargo")).resolve())
    flags = [f"--remap-path-prefix={p}={label}" for p, label in zip(paths, ["home", "carbon", "cargo"])]
    flags.extend(["-C", "link-arg=/PDBALTPATH:%_PDB%"])
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    subprocess.run(["cargo", "build", "--release", *args], cwd=ROOT, env=env, check=True)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform", TARGET, *args], cwd=ROOT))
    binary = Path(metadata["target_directory"]) / "release" / EXE
    data = binary.read_bytes()
    check_executable(data)
    entries, licenses = notices(metadata["packages"])
    files = {EXE: data, "START-HERE.txt": (ROOT / "docs/portable.txt").read_bytes(),
             "THIRD-PARTY.txt": licenses}
    manifest = {"target": TARGET, "channel": "unsigned preview", "components": entries,
                "sha256": {name: digest(blob) for name, blob in files.items()}}
    files["components.json"] = json.dumps(manifest, indent=2).encode()
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as temp:
        packed = Path(temp) / ARCHIVE.name
        with zipfile.ZipFile(packed, "w") as archive:
            for name, blob in files.items():
                archive.writestr(zipfile.ZipInfo(name), blob, compress_type=zipfile.ZIP_DEFLATED)
        packed.replace(ARCHIVE)
    ARCHIVE.with_suffix(".zip.sha256").write_text(
        digest(ARCHIVE.read_bytes()) + "  " + ARCHIVE.name + "\n", encoding="ascii")
    print("Included", len(entries), "Rust dependency records and WebView2 loader notices")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--verify-only", action="store_true")
    if not parser.parse_args().verify_only:
        build()
    verify()
