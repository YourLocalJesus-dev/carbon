"""Build Carbon Native directly from this repository."""
import os
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SOURCE = HERE / "browser"
TARGET = ROOT / ".local/target"
REV = "e58fa355d0a5ce4626c8d88d5cbb0685f9652806"
VERSION = "0.1.0-preview.8"
SVG = "engine/servo-script/dom/svg/svgsvgelement.rs"
SURFMAN = "vendor/surfman/src/base/io_surface/surface.rs"


def icon():
    return (SOURCE / "packaging/carbon.ico").read_bytes()


def stage(output):
    """Keep notices and the bundled filter lists alongside local builds."""
    for name in ("LICENSE", "js/LICENSE", "engine/LICENSE", "vendor/surfman/LICENSE-MIT",
                 "vendor/freetype-sys/LICENSE", "lists/README.txt"):
        dest = output / "notices" / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(SOURCE / name, dest)
    modified_paths = (HERE / "modified-sources.txt").read_text("utf8").splitlines()
    for path in modified_paths:
        modified = output / "notices" / path
        modified.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(SOURCE / path, modified)
    shutil.copyfile(ROOT / "docs/notices/SOURCE.txt", output / "notices/SOURCE.txt")
    shutil.copyfile(ROOT / "LICENSE", output / "notices/Carbon-AGPL-3.0.txt")
    shutil.copytree(SOURCE / "lists", output / "lists", dirs_exist_ok=True)


def memory_gib():
    """This computer's memory, or 16 if it does not say."""
    try:
        if os.name != "nt":
            return os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") / 2**30
        import ctypes
        # MEMORYSTATUSEX: its own length, a percentage, then the total and six more numbers.
        status = (ctypes.c_uint64 * 8)()
        ctypes.cast(status, ctypes.POINTER(ctypes.c_uint32))[0] = ctypes.sizeof(status)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(status):
            return status[1] / 2**30
    except (AttributeError, OSError, ValueError):
        pass
    return 16


def build_environment(debug):
    env = os.environ.copy()
    tools = ROOT / ".local/engine-tools"
    clang = tools / "clang20"
    if (clang / "libclang.dll").is_file():
        env.setdefault("LIBCLANG_PATH", str(clang))
        env["PATH"] = str(clang) + os.pathsep + env["PATH"]
    if tools.is_dir():
        env["PATH"] = os.pathsep.join([str(tools / "cmake/data/bin"),
                                       str(tools / "bin"), env["PATH"]])
    env.setdefault("CMAKE_POLICY_VERSION_MINIMUM", "3.5")
    env.setdefault("RUSTUP_TOOLCHAIN", "nightly-2026-12-17")
    # The largest crates take about 4 GiB each while they compile.
    memory = memory_gib()
    env.setdefault("CARGO_BUILD_JOBS", str(max(3, min(os.cpu_count() or 3, int(memory // 4)))))
    env.setdefault("CARGO_INCREMENTAL", "0")
    if debug:
        env.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")
    else:
        # Limit link-time memory use on machines with less than 24 GiB.
        has_room = memory >= 24
        env.setdefault("CARGO_PROFILE_RELEASE_OPT_LEVEL", "3")
        env.setdefault("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1" if has_room else "8")
        env.setdefault("CARGO_PROFILE_RELEASE_LTO", "thin" if has_room else "false")
        env.setdefault("CARGO_PROFILE_RELEASE_STRIP", "symbols")
    return env


def main():
    for name in ("Cargo.toml", "Cargo.lock", "src/main.rs", "packaging/carbon.ico"):
        if not (SOURCE / name).is_file():
            raise SystemExit(f"Missing {name} in {SOURCE}. Restore the full Carbon repository.")
    print(f"Using local Carbon Native sources in {SOURCE}")
    if "--build" in sys.argv or "--debug" in sys.argv:
        debug = "--debug" in sys.argv
        flags = [] if debug else ["--release"]
        subprocess.run(["cargo","build","--locked",*flags,"--bin","carbon-native",
                        "--target-dir",str(TARGET)],cwd=SOURCE,check=True,env=build_environment(debug))
        stage(TARGET / ("debug" if debug else "release"))


if __name__=="__main__":
    main()
