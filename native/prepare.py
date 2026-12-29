"""Prepare Carbon Native from a pinned Rust browser checkout."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SOURCE = ROOT / ".local/upstream"
TARGET = ROOT / ".local/upstream/target"
PREVIOUS = "23ec5f6c574c6c670c839f2a8b0b312a6c4f6e50"
REV = "e58fa355d0a5ce4626c8d88d5cbb0685f9652806"
VERSION = "0.1.0-preview.6"
REMOTE = "https://github.com/sanderlingbrowser/sanderling.git"
SVG = "engine/servo-script/dom/svg/svgsvgelement.rs"
SERVO = "engine/servo/servo.rs"
SURFMAN = "vendor/surfman/src/base/io_surface/surface.rs"


def git(*args):
    return subprocess.check_output(["git", "-C", str(SOURCE), *args])


def icon():
    return (HERE / 'carbon.ico').read_bytes()


def replace(text,old,new):
    if text.count(old)!=1:
        raise ValueError("Unexpected upstream source near "+old[:60])
    return text.replace(old,new)


def between(text,start,end,replacement):
    a=text.index(start)
    return text[:a]+replacement+text[text.index(end,a):]


def merge_lock(text,changes):
    """Put the packages of webview.lock, which are new or have other dependencies, into Cargo.lock."""
    def packages(text):
        head,*blocks=text.strip().split("[[package]]\n")
        found={}
        for block in blocks:
            name,version=(line.split('"')[1] for line in block.splitlines()[:2])
            order=[int(part) if part.isdigit() else 0
                   for part in version.split("+")[0].split("-")[0].split(".")]
            found[name,order[0],order[1],order[2],version]=block.strip()
        return head,found
    head,known=packages(text)
    known.update(packages(changes)[1])
    return head+"\n\n".join("[[package]]\n"+known[key] for key in sorted(known))+"\n"


def adapt(path,text):
    if path=="Cargo.lock":
        return merge_lock(text,(HERE/'webview.lock').read_text('utf8'))
    if path == SERVO:
        return replace(text, "        while self.spin_event_loop() {", """        // The final window has already saved its session. A closed media
        // process may never acknowledge shutdown. Don't keep the profile locked.
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while self.spin_event_loop() {
            if std::time::Instant::now() >= deadline {
                warn!("Timed out waiting for the engine to finish shutdown");
                break;
            }""")
    if path == SURFMAN:
        # Turn only the engine's own picture on macOS. A web view is a layer next to it, and would
        # be upside down.
        text = replace(text, """            view_info
                .superlayer
                .setSublayerTransform(sublayer_transform);""", """            view_info
                .layer
                .setTransform(CATransform3D::new_scale(1.0, scale_y, 1.0));""")
        text = replace(text, """            let (scale_y, translate_y) = if flipped {
                (-1.0, -view_info.logical_size.height)
            } else {
                (1.0, 0.0)
            };

            let sublayer_transform =
                CATransform3D::new_scale(1.0, scale_y, 1.0).translate(0.0, translate_y, 0.0);
""", "            let scale_y = if flipped { -1.0 } else { 1.0 };\n")
        text = replace(text, """        let sublayer_transform =
            CATransform3D::new_scale(1.0, -1.0, 1.0).translate(0.0, -logical_size.height, 0.0);
        view_info
            .superlayer
            .setSublayerTransform(sublayer_transform);""", """        view_info
            .layer
            .setTransform(CATransform3D::new_scale(1.0, -1.0, 1.0));""")
        return replace(text, "    superlayer: Retained<CALayer>,", "    _superlayer: Retained<CALayer>,"
                       ).replace("            superlayer,\n", "            _superlayer: superlayer,\n")
    if path == SVG:
        # SVG attributes are case-sensitive, even inside an HTML document.
        return replace(text, '.get_attribute_string_value(&LocalName::from("preserveAspectRatio"))',
                       '.get_attribute_string_value_with_namespace(&ns!(), &LocalName::from("preserveAspectRatio"))')
    if path=="Cargo.toml":
        target = "[target.'cfg(windows)'.dependencies]"
        text=replace(text, target, target + """
webview2-com = "=0.39.1"
windows = { version = "0.62", features = ["Win32_System_Com", "Win32_UI_WindowsAndMessaging", "Win32_UI_Input_KeyboardAndMouse"] }""")
        mac = "[target.'cfg(target_os = \"macos\")'.dependencies]"
        text=replace(text, mac, """[target.'cfg(any(target_os = "linux", target_os = "macos"))'.dependencies]
# The system's WebKit for websites, as WebView2 is on Windows.
wry = { version = "=0.58.2", default-features = false, features = ["os-webview"] }

[target.'cfg(target_os = "linux")'.dependencies]
# The versions that wry uses.
gdkx11 = "0.19"
gtk = "0.19"
webkit2gtk = { version = "3", features = ["v2_38"] }
# The version that winit uses.
x11-dl = "2.21"

""" + mac + """
# The versions that wry uses.
block2 = "0.6"
objc2_06 = { package = "objc2", version = "0.6" }
objc2_app_kit_03 = { package = "objc2-app-kit", version = "0.3" }
objc2_foundation_03 = { package = "objc2-foundation", version = "0.3" }
objc2-web-kit = "0.3"
""".rstrip("\n"))
        return replace(text,'default-run = "sanderling"',
            'default-run = "carbon-native"\n\n[[bin]]\nname = "carbon-native"\npath = "src/main.rs"')
    if path=="build.rs":
        return text.replace('packaging/sanderling.ico','packaging/carbon.ico').replace('"Sanderling"','"Carbon Native"')
    if path=="src/identity.rs":
        return text.replace("Sanderling","CarbonNative")
    if path=="src/tabs.rs":
        # Keep the existing media, editing and form checks before sleeping a tab.
        text=replace(text,"const SLEEP_AFTER: Duration = Duration::from_secs(10 * 60);",
                     "const SLEEP_AFTER: Duration = Duration::from_secs(5 * 60);")
        text=replace(text,"const RELEASE_AFTER: Duration = Duration::from_secs(4);",
                     "const RELEASE_AFTER: Duration = Duration::from_secs(2);")
    if path=="src/settings.rs":
        text=replace(text,"None is 10 minutes","None is 5 minutes")
    if path=="src/strip.rs":
        # Back, active tab, address field, text, secondary text, accent, selection.
        for old,new in zip(
            "dfe1e6 fafafc eaecf0 1d1f25 6b707b d9481c f8c9b5 17181c 2a2c33 1b1c21 e9eaee 9a9ea9 ff7a4a 7a3a22".split(),
            "d5e2e3 f7faf9 e5eeee 153239 52696d 006b64 b4e9df 0c171b 19292e 101d21 e9f3f1 a2b9b9 8de9d7 265955".split(),
            strict=True,
        ):
            def rgb(value):
                return "Color::from_rgb8(" + ", ".join(f"0x{x:02x}" for x in bytes.fromhex(value)) + ")"
            text=replace(text,rgb(old),rgb(new))
    if path in ("src/agent/mod.rs","src/agent/mcp.rs"):
        text=text.replace('"sanderling"', '"carbon-native"').replace('"sanderling-agent-', '"carbon-native-agent-')
    if path=="src/browser.rs":
        text=replace(text,'const APP_ID: &str = "sanderling";','const APP_ID: &str = "carbon-native";')
        text=replace(text,'folder.join("sanderling")','folder.join("carbon-native")')
        text=replace(text,'let mut updates = None;', 'let updates = None;')
        text=between(text,'        let is_on = settings.updates','\n    }',
                     '        // Carbon Native is a portable build, with no upstream program updater.')
    if path=="src/browser/reporting.rs":
        text=replace(text,'problems@sanderlingbrowser.com','')
        text=replace(text,'Row::new(&format!("To {ADDRESS}"), None)','Row::new("Choose the recipient in your mail app", None)')
    if path=="src/browser/updating.rs":
        text=text.replace('Please get it from sanderlingbrowser.com','Install a new Carbon Native build manually')
    if path=="src/running.rs":
        text=text.replace('pipe\\sanderling-', 'pipe\\carbon-native-')
    if path=="src/start_page/mod.rs":
        text=between(text,'/// The name as outlines','const NAME_HEIGHT:', '''const MARK: &str = "M50 13L42 22H15L7 13L19 3H39Z M5 16L14 26L5 36L0 30V22Z M7 39L15 30H42L50 39L39 49H19Z";
''')
        text=between(text,'const SEA:','/// Something to click on.', '')
        text=between(text,'        let size = (NAME_HEIGHT','        for (index, (site,', '''        let size = (NAME_HEIGHT * 0.82 * scale) as f32;
        let word = fonts.line("Carbon", size);
        let mark = NAME_HEIGHT * 0.84;
        let left = ((width - mark - 12.0) * scale - f64::from(word.width)) * 0.5;
        let place = Affine::translate((left, 3.0 * scale)) * Affine::scale(mark * scale / 52.0);
        let color = if theme == Theme::Light { INK } else { colors.text };
        canvas.fill(&(place * outline(MARK)), color);
        canvas.text(&word, size, (left + (mark + 12.0) * scale, 44.0 * scale), color);

''')
        text=between(text,'/// The sea,','#[cfg(test)]', (HERE/'landscape.rs').read_text("utf8")+'\n')
        text=text.replace('outline(LETTERING)','outline(MARK)').replace('BezPath, Circle, Point','BezPath, Point')
        text=text.replace('At the bottom, sanderlings run along a beach.', 'The landscape is drawn once at the bottom.')
        text=text.replace('draw_beach','draw_landscape')
    if path=='src/lib.rs':
        text=replace(text,'pub const NAME: &str = "Sanderling";','pub const NAME: &str = "Carbon Native";')
    # Keep code identifiers, license notices, bundled dependencies and provenance intact.
    return ''.join(line if line.lstrip().startswith('//') or 'copyright' in line.lower() else
                   line.replace('Sanderling','Carbon Native').replace('sanderling: ', 'carbon-native: ')
                       .replace('usage: sanderling ', 'usage: carbon-native ').replace('       sanderling --','       carbon-native --')
                   for line in text.splitlines(keepends=True))


def stage(output):
    """Keep notices and the bundled filter lists alongside local builds."""
    for name in ("LICENSE", "js/LICENSE", "engine/LICENSE", "vendor/surfman/LICENSE-MIT",
                 "vendor/freetype-sys/LICENSE", "lists/README.txt"):
        dest = output / "notices" / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(SOURCE / name, dest)
    modified_paths = [SVG, SERVO, SURFMAN]
    for path in modified_paths:
        modified = output / "notices" / path
        modified.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(SOURCE / path, modified)
    (output / "notices/SOURCE.txt").write_text(
        f"Carbon Native is based on Sanderling.\n{REMOTE}\nRevision {REV}\n"
        f"Servo base: https://github.com/sanderlingbrowser/sanderling/tree/{REV}/engine\n"
        "Modified MPL-2.0 sources are included under notices/engine.\n",
        encoding="utf8")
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
        # Optimize across crates, as the upstream project does for its downloads, unless that
        # could exhaust the memory of a 16 GB computer.
        has_room = memory >= 24
        env.setdefault("CARGO_PROFILE_RELEASE_OPT_LEVEL", "3")
        env.setdefault("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1" if has_room else "8")
        env.setdefault("CARGO_PROFILE_RELEASE_LTO", "thin" if has_room else "false")
        env.setdefault("CARGO_PROFILE_RELEASE_STRIP", "symbols")
    return env


def main():
    # The folder may hold only what an earlier build has left in a cache.
    if not (SOURCE/".git").exists():
        SOURCE.mkdir(parents=True,exist_ok=True)
        git("init","-q")
        git("fetch","--depth=1",REMOTE,REV)
        git("checkout","--detach","FETCH_HEAD")
    if git("rev-parse","HEAD").decode().strip()==PREVIOUS:
        # Revert only known generated overlays. Git refuses conflicts on checkout.
        stamp = SOURCE/".git/carbon-generated.json"
        known = json.loads(stamp.read_text("utf8"))
        changed = git("diff","--name-only","-z","HEAD").decode().split("\0")[:-1]
        if git("diff","--cached","--name-only"):
            raise SystemExit("Preserving staged engine changes.")
        for name in changed:
            data = (SOURCE/name).read_text("utf8").encode()
            if known.get(name) != hashlib.sha256(data).hexdigest():
                raise SystemExit(f"Preserving local changes to {name}")
        if subprocess.call(["git","-C",str(SOURCE),"cat-file","-e",REV]) != 0:
            git("fetch","--depth=1",REMOTE,REV)
        if changed:
            git("restore","--worktree","--",*changed)
        git("checkout","--detach",REV)
    if git("rev-parse","HEAD").decode().strip()!=REV:
        raise SystemExit("Unexpected engine revision; leave this checkout intact.")
    # Read pristine files from Git and fail closed if local edits would be lost.
    import io, tarfile
    archive=git("archive",REV,"Cargo.toml","Cargo.lock","build.rs","src",SVG,SERVO,SURFMAN)
    stamp=SOURCE/".git/carbon-generated.json"
    previous=json.loads(stamp.read_text("utf8")) if stamp.exists() else {}
    def digest(text):
        return hashlib.sha256(text.encode()).hexdigest()
    changes={}
    with tarfile.open(fileobj=io.BytesIO(archive)) as src:
        for entry in src:
            ui_files = ("src/extensions/api.js", "src/import/helper/manifest.json",
                        "src/import/helper/background.js")
            if not entry.isfile() or (not entry.name.endswith((".rs",".toml",".lock",".webidl")) and entry.name not in ui_files):
                continue
            original=src.extractfile(entry).read().decode().replace("\r\n","\n")
            new=original if entry.name.startswith("engine/") and entry.name not in (SVG,SERVO) else adapt(entry.name,original)
            import host
            new=host.integrate(entry.name,new,replace)
            if new==original and entry.name not in previous:
                continue
            dest=SOURCE/entry.name
            current=dest.read_text("utf8")
            if current not in (original,new) and previous.get(entry.name)!=digest(current):
                raise SystemExit(f"Preserving local changes to {dest}")
            changes[dest]=new
    for dest,new in changes.items():
        if dest.read_text("utf8")!=new:
            dest.write_text(new,encoding="utf8",newline="\n")
    stamp.write_text(json.dumps({p.relative_to(SOURCE).as_posix():digest(s)
                                 for p,s in changes.items()}),encoding="utf8")
    artwork=SOURCE/"packaging/carbon.ico"
    data=icon()
    if not artwork.exists() or artwork.read_bytes()!=data:
        artwork.write_bytes(data)
    print(f"Prepared Carbon Native from {REV} in {SOURCE}")
    if "--build" in sys.argv or "--debug" in sys.argv:
        debug = "--debug" in sys.argv
        flags = [] if debug else ["--release"]
        subprocess.run(["cargo","build","--locked",*flags,"--bin","carbon-native",
                        "--target-dir",str(TARGET)],cwd=SOURCE,check=True,env=build_environment(debug))
        stage(TARGET / ("debug" if debug else "release"))


if __name__=="__main__":
    main()
