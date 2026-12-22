# Carbon

Carbon has two Rust builds for Windows and a separate Linux preview. Choose Compatibility for everyday sites on Windows or Servo to try the independent Rust engine.

## Install on Windows

Close any open Carbon windows. Double-click **dist\Installer.exe** and follow the prompts. Open **Carbon Compatibility** from Start. The installer is unsigned and requires Windows 10 or later on x64 with the Microsoft Edge WebView2 Runtime. You do not need Rust to run it.

The installer adds a Start menu entry for your account and offers a desktop shortcut. It shares the existing Compatibility profile. Remove it through **Settings → Apps → Installed apps**. Your bookmarks, history and other profile data stay in `%LOCALAPPDATA%\CarbonCompatibility`.

**Tabs** — The plus button stays in place. The counter shows your position and total, such as **7 / 10**. Click the counter to advance or press **Ctrl + Shift + A** to search all tabs. The Windows Compatibility build sizes the incoming view before showing it, matches the new-tab background while loading and keeps the previous view visible until the switch.

## Install the Linux preview

On a Debian or Ubuntu desktop with WebKitGTK 4.1 packages available, save **carbon-browser_all.deb** in Downloads. Open Terminal and run

~~~sh
cd ~/Downloads
sudo apt install ./carbon-browser_all.deb
carbon-browser
~~~

You can also open **Carbon Browser** in the applications menu. Press **Ctrl + L** to type a website or search. Choose the search provider beside the address bar. Use **Ctrl + T**, **Ctrl + Tab**, **Ctrl + W** and **Ctrl + Shift + T** to open, switch, close and reopen tabs. **Ctrl + D** bookmarks a site, **Ctrl + H** opens history and **F12** opens WebKit Inspector.

The Linux preview uses Python, GTK 3 and the system WebKitGTK engine. It shares the Windows new-tab HTML and has a scrollable tab strip. Windows profiles, extension support, the Carbon tools panel and session recovery are outside this preview. Bookmarks, search preference and up to 500 recent page addresses are stored in `$XDG_DATA_HOME/carbon/state.json` (normally `~/.local/share/carbon/state.json`). WebKit manages website data separately. Remove the package with `sudo apt remove carbon-browser`. The Linux desktop test still needs to run on Linux.

## Build the installers from source

The `dist` folder is generated locally and excluded from Git. To share the packages on GitHub, attach them and their matching `.sha256` files to a release.

- **Windows** — Follow [Rebuild Carbon](#rebuild-carbon) to build Compatibility once and populate the Cargo cache. Install Python 3.11+ and Inno Setup 6. From the project folder in PowerShell run `.\tools\build-installer.ps1 -Compiler "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"`. Adjust the compiler path if needed. The script builds the portable ZIP, verifies it and creates `dist\Installer.exe`.
- **Linux** — Run `python3 tools/package-linux.py` from the project folder to create `dist/carbon-browser_all.deb`. Use `python` on Windows. To run directly on Linux, install `python3-gi gir1.2-gtk-3.0 gir1.2-webkit2-4.1` with apt, then run `/usr/bin/python3 linux/carbon.py`. Test on a Linux desktop with `CARBON_LINUX_GUI=1 /usr/bin/python3 linux/test_carbon.py -v`.

## Open the browser

These Windows launchers use local builds from the source folder. If you installed Carbon with the wizard, use Start instead.

1. Press **Windows + E**. Paste `%USERPROFILE%\Documents\ChatGPT\rustium` into the File Explorer address bar and press Enter.
2. Pick one of the launchers below. Windows may hide the `.cmd` ending.
3. Press **Ctrl + L**, type `techfoundry.in` and press Enter. For a search, try `how to learn Rust`.

| Double-click | What runs |
|---|---|
| **Open Carbon Compatibility.cmd** | Best choice here for YouTube and modern sites. Rust controls with Microsoft Edge WebView2, which uses Chromium. Requires the Windows WebView2 Runtime, already installed on this PC. |
| **Open Carbon Work.cmd** | Compatibility with a separate, persistent Work profile. Look for **[work]** in the window title. |
| **Open Carbon.cmd** | Original Rust browser with Servo 0.9.0. Uses the local GStreamer libraries for video. YouTube playback still fails in this version. |

Each opens its own browser window and has its own data folder. The engine stays the same as you browse. **Open Carbon Preview** is an old design demo.

## Phase 10 • Windows preview

The local ZIP is in `dist/Carbon-Compatibility-windows-x64-preview.zip`. Extract the entire folder, close other Compatibility windows and double-click **carbon-compat.exe**. It requires the installed Microsoft Edge WebView2 Runtime. The ZIP uses your existing Compatibility profile by default. See **START-HERE.txt** inside it for a separate preview profile, updates and removal.

This unsigned development build is for local testing. See [release checks](docs/release.md) for the packaging steps and what remains before distribution. The ZIP and its checksum are ignored by Git. The Servo build still runs from **Open Carbon.cmd**.

### Phase 10 performance check

Carbon now creates the dock controls only when first opened. It prepares the settings document on the first internal page request. Navigation callbacks skip session serialization when the saved address is unchanged. Tab search uses the existing titles and addresses without loading deferred tabs.

| Local workload | 10 reading tabs | CPU | After unloading 9 tabs | Median animation interval |
|---|---:|---:|---:|---:|
| Compatibility release | 484.4 MiB | 0.096% | 445.9 MiB | 7.60 ms |
| Servo development | 298.2 MiB | 1.303% | 259.7 MiB | 211.33 ms |
| Servo repeat | 307.2 MiB | 0.235% | 261.5 MiB | 23.28 ms |

These are [local samples](docs/phase-10-results.json) of six seconds per stage and an eight-second Servo repeat. CPU covers ten reading tabs across 16 logical processors. Working sets include browser child processes and can double-count shared memory. Callback timing uses an eleventh animated tab, closed before the unloading check. Both engines successfully reloaded a discarded page. Servo varied substantially. This test does not establish a speedup or measure live video, GPU use or battery life. Use the [benchmark setup](#cpu-and-memory-benchmark) to repeat it.

## Carbon DevTools

Press **F12**, **Ctrl + Shift + I** or click **DevTools** on the sidebar. The native panel opens below the page. It takes space from the page so you can keep browsing above it. Press **F12** again or click **Close**. Changing tabs or entering fullscreen closes the panel. Page navigation clears the last report.

| Panel | How to use it |
|---|---|
| Elements | See a compact tree with tag names, IDs and classes. Enter a CSS selector such as `main` or `h1` and press Enter to inspect a subtree. The tree has depth and size limits. |
| Styles | Inspect dimensions, spacing, fonts, colors and other computed styles for the first matching element. The selector carries over from Elements. |
| Network | Filter recorded resource timings by host or path. Up to 150 recent matches appear. Query strings are omitted. Browsers can limit timing and transfer details. |
| Timing | Check the viewport, node count, load milestones and reported transfer size where the engine exposes them. |
| Media | See playback state, audio volume, video resolution and dropped frames when available. |
| Console | Enter a JavaScript expression such as `document.title` and press Enter. Code runs in the active page. Only run code you understand. Sites can restrict evaluation. |
| Tabs | Search open titles and addresses, use the arrow keys and press Enter, or double-click a result. Deferred tabs stay unloaded until selected. |

Press **Run** for an updated snapshot. Reports cover the main document. They use the page's JavaScript environment and can be influenced by that page. The panel does not continuously record requests, retain console logs, inspect cross-origin frames or provide a breakpoint debugger. In Compatibility, **Shift + F12** opens separate WebView2 developer tools for deeper debugging.

## Settings and customization

Click **Settings** at the bottom of the sidebar, press **Ctrl + ,** or type `carbon://settings` in the address bar. Settings open in a tab and work offline.

![Carbon settings with search, color and new tab controls](docs/settings.png)

1. **Search engine** applies to address bar searches and newly opened start pages. Choose DuckDuckGo (the default), Google, Brave Search, Bing or Ecosia. Already open start pages keep their previous search form. Press Home to refresh it.
2. **On startup** defaults to Continue browsing. Select Open a new tab to skip the previous session after a clean shutdown. Recovery after an unexpected exit stays available.
3. **Browser color** changes the tab strip, sidebar, toolbar and button highlights. Try Mint, Iris, Clay or Lake. Windows high contrast uses system controls.
4. **Show sidebar labels** switches between icons and labels. You can also press **Ctrl + Shift + B**.
5. **New tab** offers Alpine dusk, Match browser and Midnight. Turn off site shortcuts for a simpler page. The two solid backgrounds skip the landscape drawing code.
6. **Restore defaults** resets these six choices for this profile. It leaves your history, tabs and bookmarks alone.

Preferences are saved automatically to `settings.txt` in the [current profile](#your-data). Work, personal and Servo profiles can have different settings. Use **Ctrl + T** to see the new start page.

| Type in the address bar | What opens |
|---|---|
| `carbon://settings` | Search and appearance controls |
| `carbon://privacy` | Privacy policy, local storage and deletion controls explained |
| `carbon://terms` | Terms of use for the preview |
| `carbon://about` | Browser engines and keyboard shortcuts |

These addresses are Carbon shortcuts to bundled pages. They stay out of web history and bookmarks. After restarting, internal tabs become new tabs. External links and searches still require an internet connection.

## Phase 8 • Native browser design

![Carbon’s new tab page with a solid search field and shortcuts](docs/new-tab.png)

Both browsers use solid tabs, toolbars, sidebars and search fields in every profile. Close and reopen Carbon to see the updated interface. Your bookmarks and history stay in place.

- **Sidebar** — Click the menu at the top left or press **Ctrl + Shift + B** to switch between icons and labels. Bookmarks, History and Downloads are at the top. Free memory and Clear data are at the bottom. Both ask before changing your tabs or data.
- **Tabs** — The active tab has a light background, a teal dot and an **×**. Click **+** to open a tab. The right arrow at the far end of the strip selects the next tab. The strip adjusts to the available space. Use **Ctrl + 1** through **Ctrl + 8** or **Ctrl + 9** for the last tab.
- **Address bar** — Press **Ctrl + L** and type a website or search. Press Enter or click the arrow inside the address bar. The star toggles a bookmark. The magnifying glass opens Find. Hover over a toolbar button for its label.
- **New tab** — Search with the selected provider or use the five optional site shortcuts. The landscape and icons are built in. Opening the page needs no image, font or wallpaper downloads. Clicking a shortcut visits the linked site.
- **Keyboard and contrast** — Tab and Shift + Tab move through toolbar controls. In a Windows contrast theme the toolbar uses system controls and labels, and the wallpaper disappears. F11 hides the toolbar and sidebar together.

The window uses native controls with on-demand drawing, cached tab labels and Windows icon fonts. The new tab page paints its fixed-resolution landscape once per load. It has no background animation or timer.

### Performance after the redesign

| Workload | Compatibility MiB | CPU | Servo MiB | CPU |
|---|---:|---:|---:|---:|
| 1 reading page | 346.3 | 0.188% | 221.5 | 1.431% |
| 5 reading pages | 395.2 | 0.082% | 250.9 | 0.047% |
| 10 reading pages | 475.8 | 0.082% | 286.9 | 0.035% |
| 10 plus animation | 537.3 | 6.082% | 299.3 | 14.657% |
| 10 after unloading 9 | 409.1 | 0.035% | 247.7 | 0.070% |

This run used the same local reading and animation pages as [Phase 7](#cpu-and-memory-benchmark). The numbers include the redesigned native controls and the browser process tree. They measure the loaded test pages, not a collection of blank new tabs. Each measurement is a short average on this PC. Small changes can be normal run-to-run variation. [View the Phase 8 results](docs/phase-8-results.json).

## Everyday controls

- **Navigate** with Back, Forward, Reload, Home and Go. A disabled arrow means there is no page in that direction. Home opens the search page. The address bar accepts websites or searches with your chosen provider. Local addresses like `localhost:5173` default to HTTP. Other domains default to HTTPS.
- **Use tabs** with the plus button, position counter and Close. In high contrast, brackets mark the selected tab. Up to six tabs are visible at once. When the strip fills up, numbered labels follow the selected tab. Press **Ctrl + Shift + A** to find any open tab. Closing the last tab opens a fresh one.
- **Save a page** with the star or Ctrl + D. Repeat to remove it. Bookmarks and History open menus of saved URLs.
- **Reopen a closed page** with Ctrl + Shift + T. Carbon remembers the last 20 closed web addresses until you quit or clear history. It reloads the URL. Unsaved forms and scroll position are lost.

## Phase 7 • Privacy, performance and accessibility

### Separate work and personal browsing

Open **Open Carbon Work.cmd** for work and **Open Carbon Compatibility.cmd** for personal browsing. Each keeps its own website data, bookmarks, history and session. Work data stays on disk under `%LOCALAPPDATA%\CarbonCompatibility\profiles\profile-work`. Both windows can save files into the same Windows Downloads folder. Anyone with access to your Windows account can open either profile.

For another profile, open PowerShell in this folder, run the following lines and look for **[study]** in the window title. Use 1–32 English letters, numbers, underscores or hyphens. Names ignore case. The same steps work with `Open Carbon.cmd` for a separate Servo profile.

~~~powershell
$env:CARBON_PROFILE = "study"
& ".\Open Carbon Compatibility.cmd"
Remove-Item Env:CARBON_PROFILE
~~~

### Choose what to clear

- **History → Clear history** removes Carbon's visit list and recently closed tabs for the current profile.
- **Ctrl + Shift + Delete** asks for confirmation with **No** selected. Compatibility also clears WebView2 browsing history, cookies, site storage, disk cache and settings including site permissions. This can sign you out. Wait for the completion message. Servo clears only Carbon history and recently closed tabs.
- Both options keep bookmarks, downloaded files and open tabs, including their saved session addresses. Close pages you want to forget before clearing. Open pages may immediately write new site data.

### Permissions and background tabs

Compatibility uses WebView2's permission prompts and asks the runtime to avoid saving new decisions. It denies new permission requests from background tabs. Autoplay stays under the engine's normal policy. Existing grants can still apply. Servo declines permission requests because its callback does not identify the requesting frame.

To try a harmless request, run `python tools/browser-check.py` and open `http://127.0.0.1:8766/`. Click **Ask for notification permission**. Choose **Block** if prompted. The test page displays the result without sending a notification. Press **Ctrl + C** in PowerShell to stop the server.

Compatibility requests a lower memory target for hidden tabs and restores the normal target when selected. It keeps media running. The runtime decides how much memory it can release. To compare on your PC, open Task Manager with **Ctrl + Shift + Esc** and watch Carbon and its WebView2 processes while switching tabs.

### Free memory without closing tabs

Save any work in other tabs first. Select the page you want to keep running. Press **Ctrl + Shift + M** and confirm to unload background web pages. Tab addresses remain available. Select an unloaded tab to reload its address.

**Unloading discards unsaved edits, page history, scroll position and playback in affected tabs.** Compatibility skips tabs reporting audio playback or waiting on a popup. Servo can interrupt background audio. Keep calls, downloads and important media in the foreground or leave the tabs loaded. Ordinary tab switches never trigger this command.

On startup, both engines now wait until you select a restored tab to create its browser view. The toolbar updates visible labels only when they change. Servo also combines repeated wake requests into one trip through its event loop.

### CPU and memory benchmark

Phase 7 baseline measured on this Windows PC with 16 logical processors. RAM is the average summed working set in MiB across Carbon and its children, including the WebView2 processes. Shared pages can count more than once. CPU is the average percentage of total machine capacity. Dedicated GPU memory and GPU utilization are outside the measurement.

| Local workload | Compatibility RAM | CPU | Servo RAM | CPU |
|---|---:|---:|---:|---:|
| 1 loaded | 337.6 | 0.19% | 220.1 | 2.49% |
| 5 loaded | 395.1 | 0.14% | 251.3 | 0.01% |
| 10 loaded | 479.4 | 0.175% | 286.3 | 0.07% |
| 10 plus animation | 535.3 | 6.32% | 308.0 | 14.52% |
| 10 after unloading 9 | 410.1 | 0.07% | 258.9 | 0.08% |

With ten reading tabs loaded, working set changed from **493.3 to 479.4 MiB** in Compatibility and **320.9 to 286.3 MiB** in Servo. Servo now avoids creating blank views on restore. With only the first page loaded, private committed memory dropped from 219.4 to 132.0 MiB. In Compatibility, unloading nine background pages reduced private commit from 427.2 to 245.2 MiB. Private commit measures memory reserved against Windows' commit limit, which can include paged-out memory.

**Limits.** These are single runs with fresh profiles. Animation CPU rose from 4.86% to 6.32% in Compatibility and from 13.42% to 14.52% in Servo. First page times also varied across launches. These samples do not establish a general speedup. Heavy sites, videos and network delays will produce different numbers. [Raw measurements before and after](docs/phase-7-results.json) include private commit, process counts and startup times.

The test uses the launchers' executables (Compatibility release and Servo development). It restores 11 addresses, then activates pages one at a time. Each reading page contains 300 short articles. The last page also updates a counter on every animation frame. The script closes that page before unloading. Each stage settles for two seconds, with eight extra seconds for process exit after unloading. The script samples every half second for about eight seconds per stage and verifies that a discarded page reloads.

To repeat this test, open PowerShell in the project folder with both builds installed. The first command loads the local build environment. The second installs the process measurement package into the project. The test creates its own profiles and opens one Carbon window at a time. Leave those windows alone until they close.

~~~powershell
. .\tools\desktop-env.ps1
uv pip install --python (Get-Command python).Source --target .local/bench-tools psutil==7.2.2 comtypes==1.5.0
python tools/benchmark.py --output .local/results.json
~~~

Use `--engine compat` or `--engine servo` for a single build. Use `--seconds 30` for longer samples. The script only confirms unloading inside its own test windows. Benchmark pages come from a temporary local server.

### Browse with the keyboard

Press **Ctrl + L** to focus the address bar. **Tab** moves to Go and **Shift + Tab** moves back to Home. Continue through visible, enabled controls. **Enter** activates a button. **Esc** returns to the page or closes Find. Webpage forms keep their own Tab behavior. The new tab page uses system colors and visible focus outlines. To check high contrast, choose a contrast theme in Windows Accessibility settings and open a new tab.

Windows UI Automation verified the names, roles and keyboard focusability of Address, Find, Go and Done in both builds. The test also verified Tab moves from Address to Go. To repeat it after the benchmark setup, run `python tools/benchmark.py --accessibility-only --output .local/accessibility.json` and leave the keyboard idle until both windows close. The local Compatibility tests emulate forced colors and check text, background and borders on the new tab page. Spoken screen reader output and a full Windows contrast theme walkthrough remain unverified.

## Phase 6 • Media and recovery

For YouTube, double-click **Open Carbon Compatibility.cmd**, go to youtube.com and start a video. If it starts silently, check the player's volume and look for **Muted** on the tab. Press **Ctrl + M** to toggle tab sound. In Servo this shortcut affects audio and video elements already on the main page. It may miss embedded players and resets on navigation.

- **Fullscreen** — Use the player's fullscreen button for the video, or **F11** for the entire page. **Esc** exits fullscreen. Switching tabs returns to the normal toolbar.
- **Background tabs** — Press **Ctrl + T** during playback, then **Ctrl + Shift + Tab** to go back. Carbon keeps loaded tabs alive. Sites can still pause hidden players, and Windows can throttle background work.
- **Restart** — With Continue browsing selected, close the window with the X while two sites are open. Open the same launcher again. The selected site loads first. Other restored sites wait until you select them, reducing startup work.
- **Recovery** — If a tab reports a crash, use **F5** to try its address again. After an unexpected shutdown, reopen the same launcher. Choose **Yes** to restore or **No** to discard the saved tabs and start fresh. If the same site keeps crashing on startup, choose **No**.

To check sound without streaming, run `python tools/browser-check.py` from the project folder and visit `http://127.0.0.1:8766/media`. Look for a moving ball, test **Fullscreen video**, then press Play on the audio control at a comfortable volume. The tone lasts eight seconds. Press **Ctrl + C** in PowerShell to stop the server.

## Phase 5 • Files, forms and search

**Use Carbon Compatibility for websites with complex forms and downloads.** It uses WebView2's standard file picker, download manager, right-click menus and script dialogs. Carbon keeps the original form request when a user opens a new tab, including a POST body.

| Task | Carbon Compatibility | Carbon with Servo |
|---|---|---|
| Download | Click a download link or right-click it and choose the save option. Use **Downloads** to check your files. | Right-click a public HTTP or HTTPS link and choose **Save link as**. Pick a new name on a local NTFS drive. **Downloads** shows the last 12 transfers in this session. |
| Upload | Click **Choose Files** and select files in Windows. Sites can also accept drag and drop. | File inputs open a Windows picker with single or multiple selection. Folder uploads and file-type filters are limited. |
| Complete a form | Use the normal text fields, dropdowns, checkboxes and submit button. | Basic fields, dropdowns, alerts and confirmations are supported. JavaScript text prompts and some custom controls remain limited. |
| Right click | Options depend on whether you clicked a link, selected text, an image or the page. | Carbon shows the options sent by Servo, plus Find, Bookmark and public link saving when applicable. |
| Find text | Click **Find** or press **Ctrl + F**. Type to highlight matches and see the count. | Type and press **Enter**. The page script selects one result at a time. It searches individual text nodes in the main document. |

**Servo download limits.** Servo makes a fresh request through Windows curl without browser cookies. Signed-in links, generated files and form-based downloads may fail or return a login page. Use Compatibility for these. Keep Servo open until the transfer finishes. It refuses to overwrite files and needs support for Windows download zone metadata and hard links. Ctrl + S saves the public URL response, which can differ from the page you see.

**Find tips.** Use Enter for the next result or Shift + Enter for the previous one while the search field has focus. Press Esc in that field or click Done to close it. In Servo, search runs in the page context, so avoid entering sensitive text there.

### Try it locally

1. In the project folder, type **powershell** into File Explorer's address bar and press Enter.
2. Run `python tools/browser-check.py`. Keep the terminal open.
3. In Carbon, press **Ctrl + L** and open `http://127.0.0.1:8766/`.
4. Find `orchid` and move between the two results. Right-click the sample link and save the test file.
5. Click **Submit test** while the form is empty to check validation. Enter a made-up name, change the colour, pick the sample file and submit again. Look for **Form and sample file received**.
6. Press **Ctrl + C** in the terminal to stop the server. It listens only on this PC, accepts up to 1 MB and keeps submissions in memory only. Use the sample file for this test.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| Ctrl + L or Alt + D | Select the address bar |
| F6 | Move from page to address bar or back |
| Tab / Shift + Tab in the toolbar | Next / previous control |
| Ctrl + Shift + Delete | Confirm clearing browsing data for this profile |
| Ctrl + K or Ctrl + E | Start typing a search or address |
| Enter / Esc in the address bar | Go or cancel editing |
| Alt + Enter in the address bar | Open typed address or search in a new tab |
| Alt + Left / Right | Back or forward |
| Alt + Home | Home |
| Ctrl + R or F5 | Reload |
| Ctrl + T | Open a new tab |
| Ctrl + Shift + A | Search open tabs |
| Ctrl + Shift + K | Duplicate the current address in a new tab |
| Ctrl + Shift + Page Up / Page Down | Move the active tab left or right |
| Right-click a tab / middle-click a tab | Show tab actions / close that tab |
| F12 or Ctrl + Shift + I | Toggle docked Carbon DevTools |
| Ctrl + Shift + C / Ctrl + Shift + J | Open Elements / Console |
| Shift + F12 | Open WebView2 tools in Compatibility |
| Ctrl + W or Ctrl + F4 | Close current tab |
| Ctrl + Tab or Ctrl + Page Down | Next tab |
| Ctrl + Shift + Tab or Ctrl + Page Up | Previous tab |
| Ctrl + 1 through Ctrl + 8 | Select the corresponding tab |
| Ctrl + 9 | Select the last tab |
| Ctrl + Shift + T | Reopen a closed page |
| Ctrl + F | Find in page |
| F3 or Ctrl + G | Next match |
| Shift + F3 or Ctrl + Shift + G | Previous match |
| Ctrl + J | Downloads |
| Ctrl + S | Save As |
| Ctrl + P | Print in Compatibility |
| Ctrl + D | Toggle bookmark |
| Ctrl + , | Open Settings |
| Ctrl + Shift + B | Expand or collapse the sidebar |
| Ctrl + B / Ctrl + H | Bookmarks or history |
| Ctrl + plus / minus / 0 | Zoom in, zoom out or reset |
| F11 / Esc | Toggle page fullscreen / leave fullscreen |
| Ctrl + Shift + M | Confirm unloading background web pages |
| Ctrl + M | Toggle sound for the tab (see Servo limits above) |
| Ctrl + Shift + O | Send the current web address, including any search terms, to your Windows default browser |


## What works on this PC

**Compatibility** loaded TechFoundry with Lenis and the 2,048-pixel r00tgeist image, created a WebGL 2 context on Form65 and played a muted public YouTube video. The automated live test also exercised navigation, bookmarks, tab switching and reopening closed tabs. The result covers those pages and that video. Other sites, sign-ins, protected streams, extensions, downloads and permission prompts may behave differently from full browsers.

**YouTube performance** varies with the stream, GPU, network and other running programs. Rust handles the window and tab controls. WebView2 handles YouTube playback. For a quick check, right-click the video and choose **Stats for nerds**. Watch the dropped frame count over time. If it keeps climbing at 4K, try **Settings → Quality → 1080p** or **720p**.

In a 15-second sample of *Big Buck Bunny* on the optimized build, YouTube selected 480p. The player counted 451 frames with no additional drops or waits. F11 filled the 1920 × 1080 display and playback continued in a background tab. In a separate run alongside other tests, YouTube switched from 480p to 4K, dropped 14 of 507 frames and reported one wait during the sample. Fullscreen display size and stream resolution are separate.

**Servo** rendered the 3D chip and keyboard, scrolled through TechFoundry and played the local WebM and WAV tests. Both playback clocks advanced with sound muted. The tests do not check speaker output. One r00tgeist image was missing. The YouTube player reported an unsupported browser and the build lacks MediaSource for adaptive streaming. Leave Windows graphics selection at its default on this PC. An experimental version that requested the high-performance GPU crashed during testing.

## Your data

These are development builds. Use public test pages and avoid sensitive logins. Site isolation and permission handling have not been audited. Use one window per profile to avoid competing profile writes.

Paste `%LOCALAPPDATA%\Carbon` for Servo or `%LOCALAPPDATA%\CarbonCompatibility` for WebView2 into File Explorer. Each stores bookmarks and up to 200 recent web addresses in plain text. Compatibility also keeps a persistent WebView2 profile with site data. **History → Clear history** removes Carbon's visit list and closed-tab list. Cookies, bookmarks, WebView2 data and open tabs remain.

The first window per profile saves open tabs to `session.txt` in plain text. HTTP and HTTPS addresses can contain private search terms. Close unwanted tabs before quitting. Clearing history leaves this file in place. Carbon saves tab order and selection, plus Compatibility's mute setting. Other pages and addresses with embedded credentials reopen as blank tabs. Carbon reloads addresses without restoring form submissions, unsaved edits, scroll positions, back/forward lists or playback times.

## Rebuild Carbon

Skip this section if the launchers already work. Close the version you want to rebuild. In the project folder, type **powershell** into File Explorer's address bar and press Enter. Run the first line with both dots to prepare this PC's tools.

~~~powershell
. .\tools\desktop-env.ps1
~~~

For Compatibility run

~~~powershell
cargo build --release --locked --manifest-path compatibility/Cargo.toml
cargo test --locked --manifest-path compatibility/Cargo.toml
~~~

For Servo run

~~~powershell
cargo build --locked --manifest-path desktop/Cargo.toml
cargo test --locked --manifest-path desktop/Cargo.toml
~~~

Cargo turns Rust code into the app. The Compatibility launcher prefers the optimized release build and falls back to debug when it is missing. Rebuild with `--release` after editing Compatibility. Wait for **Finished** and double-click the matching launcher. A fresh Servo build can take over half an hour. The root Cargo.toml builds the older terminal reader.

To repeat the optional live Compatibility test, use the command below. It creates a separate temporary profile, visits public sites and opens a visible window for muted YouTube playback, fullscreen and background tab checks. Network conditions, consent screens and website changes can affect the results.

~~~powershell
cargo test --release --locked --manifest-path compatibility/Cargo.toml -- --ignored --nocapture
~~~


### Run the Phase 5–7 checks

After loading the desktop tools as shown above, run these lines from the project folder. The tests start their own temporary servers and profiles. The Compatibility test uses a generated file. The Servo test supplies a downloaded sample to the engine's picker request. Neither test selects your documents. Compatibility tests cleanup using temporary cookies and local storage. The tests also check separate history files and WebView2 memory targets. The media checks run muted. Recovery tests simulate failure notifications and unclean shutdowns without killing a running browser.

~~~powershell
$env:CARBON_LOCAL_TEST = "1"
cargo test --locked --manifest-path compatibility/Cargo.toml -- --include-ignored --nocapture
Remove-Item Env:CARBON_LOCAL_TEST
cargo test --locked --manifest-path desktop/Cargo.toml -- --include-ignored --nocapture
~~~

### Try the motion test

1. Open PowerShell in the project folder as described under **Rebuild Carbon**.
2. Run `python -m http.server 8765 --bind 127.0.0.1 --directory desktop/tests`. Leave this window open.
3. In Carbon, press **Ctrl + L**, enter `http://127.0.0.1:8765/motion.html` and press **Enter**.
4. Look for a moving mint dot, **Completed**, an increasing frame count and **GL red 255**. Scroll down and watch the scroll number change. The small video should show a bouncing ball. The animation libraries load from jsDelivr, so this test needs internet access.
5. Press **Ctrl + C** in PowerShell to stop the test server.

## Sharing the project on GitHub

The repository contains source code, launchers, documentation, screenshots and local test fixtures. The launchers need a local build. After cloning, build Compatibility first on Windows with Rust MSVC, Visual Studio C++ build tools, the Windows SDK and WebView2 installed. With a system Rust installation, run `cargo build --release --locked --manifest-path compatibility/Cargo.toml` from the project folder. The local environment script expects this PC’s private tool folders.

Run `git status --short` to review changes and `git add --dry-run .` to preview what Git would stage. The `.local` folder, Rust build directories, personal profiles and generated executables should stay out of commits. Keep the Cargo lockfiles. A clean Servo rebuild needs internet access to fetch its JavaScript library and may take a while.

## Project guide

- `desktop/src/dock.rs` owns the on-demand Windows panel and tab search. `desktop/src/inspect.js` builds the page reports.

- `desktop/src/settings.rs` and `desktop/src/settings.html` implement local pages and profile preferences for both engines.

- compatibility/src/main.rs runs the optional WebView2 version. Its optimized executable is `compatibility/target/release/carbon-compat.exe`.

- desktop/src/main.rs connects Servo 0.9.0, native windows, animation scheduling, tabs and input.
- `desktop/src/bar.rs` handles shared Windows controls and keyboard navigation. `desktop/src/chrome.rs` draws the tabs, toolbar and sidebar using Windows GDI. Both builds embed `desktop/src/newtab.html`.
- desktop/src/session.rs saves tab addresses and handles recovery for both builds.
- desktop/src/library.rs handles addresses, bookmarks and history.
- desktop/target/debug/carbon.exe is the Windows build. The root Cargo.toml builds the older terminal reader.
- Local tools and executables are excluded from Git. This setup uses Rust MSVC, Microsoft C++ 14.44, Windows SDK 26100, Clang 20, CMake, Ninja, Python and uv. A fresh clone needs [Servo's Windows prerequisites](https://book.servo.org/building/windows.html) and a compatible [GStreamer installation](https://gstreamer.freedesktop.org/download/).
- On this machine the Servo launcher uses GStreamer 1.28.10. To restore those packages with uv installed, run the commands below from the project folder. The second command builds MSVC import libraries from the installed runtime DLLs. It requires the local MSVC tools configured in tools/desktop-env.ps1.

~~~powershell
uv pip install --target .local/gst --no-deps gstreamer-libs==1.28.10 gstreamer-plugins==1.28.10 gstreamer-cli==1.28.10 gstreamer-ext-runtime==1.28.10 gstreamer-plugins-libs==1.28.10
.\tools\media-imports.ps1
~~~

See the [roadmap](ROADMAP.md) for upcoming phases.
