# Carbon for Windows

Carbon is a Rust browser built with Servo and native Windows controls. Phase 4 adds a dark glass-inspired toolbar, a collapsible sidebar and an illustrated new-tab page.

## Open Carbon

1. Press **Windows + E** to open File Explorer.
2. Click the address bar, paste this path and press **Enter**.

   ~~~text
   %USERPROFILE%\Documents\ChatGPT\rustium
   ~~~

3. Double-click **Open Carbon.cmd**. Windows may hide the last part of the name. Choose **Open Carbon**, the one without **Preview**.
4. Look for a dark toolbar, a sidebar with a **C** and a landscape with a clock. If the old white toolbar appears, close that older window and launch from the folder again.

Use the launcher each time. It tells Windows where to find the video libraries. The old carbon-desktop.exe and Open Carbon Preview.cmd are earlier builds. Keep the project and its .local folder together.

## Take a quick tour

- **Visit a website.** Press **Ctrl + L**, type **techfoundry.in** and press **Enter**. You can also click the right arrow inside the address bar. The arrows on the left go back and forward.
- **Search.** Type a few words into the address bar or use the large search box on the start page. Both send searches to DuckDuckGo. A bare domain opens with HTTPS.
- **Open another tab.** Click **+** beside your tabs. Click a tab to select it. The down arrow cycles through tabs. The small **×** on the tab row closes the current tab. Closing the last tab brings back the start page.
- **Expand the sidebar.** Click the three lines under the C or press **Ctrl + S**. This reveals labels for Home, Bookmarks and History. At narrow widths the sidebar stays compact. Widen the window to see the labels.
- **Save a page.** Click the star beside the address. A filled star means the page is saved. Click again to remove it. Reopen a saved page from the sidebar or press **Ctrl + B**.
- **Revisit a page.** Press **Ctrl + H** and choose an address. Bookmarks and recent visits survive a restart. Open tabs do not.

The clock uses your computer's local time. The landscape is drawn on this PC. The toolbar uses static highlights and gradients. Live blur and refraction are planned for later phases.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl + L | Select the address bar |
| Enter / Esc | Open the typed address or cancel editing |
| Ctrl + S | Expand or collapse the sidebar |
| Ctrl + T / Ctrl + W | Open or close a tab |
| Ctrl + Tab | Switch to the next tab |
| Ctrl + D | Save or remove the current bookmark |
| Ctrl + B / Ctrl + H | Open bookmarks or history |
| Alt + Left / Alt + Right | Back or forward |
| Ctrl + R or F5 | Reload |
| Ctrl + Shift + O | Open this web address in your Windows default browser |
| F6 | Return to the start page |
| F7 / F8 | Back or forward |

On some laptops, hold Fn while pressing a function key.

## Animation, 3D and video

Carbon now enables WebGL and WebGL 2 for 3D graphics. It also runs animation frames while the active page is moving and uses GStreamer to decode video. The current build is a development build, so demanding pages can run slowly.

| Tested in Carbon on this PC | Result |
|---|---|
| [TechFoundry](https://techfoundry.in/) | The 3D chip rendered and Lenis scrolling reached the footer. One r00tgeist image was missing and the page logged a ResizeObserver warning. Some effects remain unverified. |
| [Form65](https://form.techfoundry.in/) | The 3D keyboard rendered and the keys lifted to expose switches on scroll. |
| Local motion test | GSAP completed, Lenis responded to the wheel, WebGL 2 produced the expected red pixel and the WebM clip played and looped. |
| YouTube | The watch page, comments and recommendations loaded. The video player showed an unsupported-browser error at 0:00. Servo 0.9.0 in this build lacks MediaSource, an API used for adaptive streaming. |

For YouTube or a player that stays blank, press **Ctrl + Shift + O**. Windows opens the current HTTP or HTTPS address in your default browser. That browser gets the full address, including search terms. Carbon keeps your tab open. This shortcut does nothing on the start page.

Leave the Windows graphics preference for Carbon at its default on this laptop. An experimental build that requested the high-performance GPU crashed in all three graphics tests. The default selection passed the reruns.

### Try the motion test

1. Open PowerShell in the project folder as described under **Rebuild Carbon**.
2. Run `python -m http.server 8765 --bind 127.0.0.1 --directory desktop/tests`. Leave this window open.
3. In Carbon, press **Ctrl + L**, enter `http://127.0.0.1:8765/motion.html` and press **Enter**.
4. Look for a moving mint dot, **Completed**, an increasing frame count and **GL red 255**. Scroll down and watch the scroll number change. The small video should show a bouncing ball. The animation libraries load from jsDelivr, so this test needs internet access.
5. Press **Ctrl + C** in PowerShell to stop the test server.

## Your data

**Use public test pages only.** Avoid logins, banking and private documents. Sandboxing, permissions and site isolation have not been validated. Use one Carbon window with multiple tabs to avoid competing writes to your profile.

Carbon stores bookmarks and up to 200 recent HTTP or HTTPS visits in plain text. Addresses can contain search terms and personal data. Paste this path into File Explorer to find bookmarks.txt and history.txt.

~~~text
%LOCALAPPDATA%\Carbon
~~~

To erase saved visits, choose **History → Clear history** and confirm. This leaves bookmarks, cookies and each open tab's back and forward list alone.

## Rebuild Carbon

Skip this section if the launcher works. To rebuild after a code change, close all Carbon windows. In File Explorer, open the rustium folder, type **powershell** in the address bar and press Enter. Paste each line below separately, then press Enter.

~~~powershell
. .\tools\desktop-env.ps1
cargo build --locked --manifest-path desktop/Cargo.toml
~~~

Keep both dots on the first line. That command selects this PC's local compiler and SDK. Cargo turns the Rust code into the Windows app. Wait for **Finished**, then double-click **Open Carbon.cmd**. The first build can take over half an hour. If you see an error, save the first error message and the lines below it.

For automated checks, run the following in that same terminal.

~~~powershell
cargo test --locked --manifest-path desktop/Cargo.toml
~~~

## Project guide

- desktop/src/main.rs connects Servo 0.9.0, native windows, animation scheduling, tabs and input.
- desktop/src/bar.rs lays out Windows controls. desktop/src/glass.rs paints them. desktop/src/newtab.html is compiled into the app.
- desktop/src/library.rs handles addresses, bookmarks and history.
- desktop/target/debug/carbon.exe is the Windows build. The root Cargo.toml builds the older terminal reader.
- Local tools and executables are excluded from Git. This setup uses Rust MSVC, Microsoft C++ 14.44, Windows SDK 26100, Clang 20, CMake, Ninja, Python and uv. A fresh clone needs [Servo's Windows prerequisites](https://book.servo.org/building/windows.html) and a compatible [GStreamer installation](https://gstreamer.freedesktop.org/download/).
- On this machine the launcher uses GStreamer 1.28.10. To restore those packages with uv installed, run the commands below from the project folder. The second command builds MSVC import libraries from the installed runtime DLLs. It requires the local MSVC tools configured in tools/desktop-env.ps1.

~~~powershell
uv pip install --target .local/gst --no-deps gstreamer-libs==1.28.10 gstreamer-plugins==1.28.10 gstreamer-cli==1.28.10 gstreamer-ext-runtime==1.28.10 gstreamer-plugins-libs==1.28.10
.\tools\media-imports.ps1
~~~

See the [roadmap](ROADMAP.md) for upcoming phases.
