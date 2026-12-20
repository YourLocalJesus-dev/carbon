# Carbon on Windows

Carbon is a browser project written in Rust. You can already try a graphical preview. **You do not need to install anything or type commands to open it on this PC.**

## Open the preview

1. Press **Windows + E** to open File Explorer.
2. Click the address bar at the top, paste the folder path below and press **Enter**.

   ~~~text
   %USERPROFILE%\Documents\ChatGPT\rustium
   ~~~

3. Double-click **Open Carbon Preview.cmd**. Windows may hide the last part of the name and show **Open Carbon Preview**. A black window may appear while it starts. Leave it open.
4. Look for a dark green page headed **Try the browser engine.** Click **Test JavaScript** twice. The message below should say **Click received. Total clicks: 2**. This tests whether the page can respond to you.
5. Click **Open Example Domain** to load a public website. This part needs internet. Resize the window by dragging its edge.
6. Click **X** to close the preview. Double-click the launcher again to get back to the test page.

**Use public test pages only.** Avoid passwords, banking and personal data. This is an experimental build.

## What am I looking at?

A browser engine reads the code behind a website and draws the page. Servo is the engine we are trying. The preview runs our test page in Servo's own window. You may see the Servo name. Carbon's own Rust window is still under development. Tabs, saved bookmarks and Carbon's custom address bar are planned for later.

The first page is stored on your computer. To experiment, open the preview folder, right-click index.html and choose Open with → Notepad. Change the words “Try the browser engine.”, save with Ctrl + S and reopen the preview. Double-clicking the HTML file itself may open your usual browser instead.

## Help if something goes wrong

- **I cannot find the file.** Search File Explorer for Open Carbon Preview. Keep the launcher in the project folder with preview and .local.
- **The online page fails.** Check your connection in your usual browser. The green test page should still open offline.
- **Servo is missing.** Close the preview. Open the rustium folder, click the address bar, type powershell and press Enter. A terminal is a window where you can type instructions. Paste the following line and press Enter. Wait for “Ready”, then double-click the launcher again.

  ~~~powershell
  .\tools\setup-preview.ps1
  ~~~

  This checks the local ZIP or downloads about 104 MB from the [official Servo release](https://github.com/servo/servo/releases/tag/v0.9.0). It verifies the file before unpacking it inside .local. If Windows blocks a script, keep the error message and share it for help.

## Optional lesson — run the text browser

This is the older Phase 1 program. It shows words and numbered links inside the terminal. Use the PowerShell steps above to open a terminal in the project folder. Copy one line at a time and press Enter after each.

~~~powershell
. .\tools\local-rust.ps1
cargo run --locked -- https://www.iana.org/help/example-domains
~~~

Keep both dots on the first line. It tells this terminal where to find Rust. Cargo is Rust's tool for building and running programs. The second line turns the source code into an app and opens the specified website. The first build may take a while. The local Rust setup is specific to this PC.

When you see carbon>, type **1** and press Enter to follow the first link. Try **back**, **forward**, **reload**, then **quit**. You can also type a website address. Closing the program clears its history. This version passes addresses to Windows curl, extracts text and skips scripts and images.

To check that the code still works after a change, run this in the same terminal.

~~~powershell
cargo test --locked
~~~

Look for **3 passed** and **0 failed**. These checks cover addresses, links and history in the text browser.

## For developers — Phase 2

- The root Cargo.toml builds the text reader. The separate desktop/Cargo.toml keeps the large engine dependency out of that build.
- desktop/src/main.rs is the experimental embedded Servo 0.9.0 host. It connects a native window, repaint requests, mouse events, scrolling and resizing. It is uncompiled here. Keyboard input and the rest of the browser controls are pending.
- The preview launcher uses the upstream Windows x64 servoshell executable. Its success does not validate the embedded host.
- Follow [Servo's Windows setup](https://book.servo.org/building/windows.html) for the MSVC toolchain, C++ ATL and SDK. The workspace GNU setup above only covers Phase 1. With a provisioned MSVC environment, run cargo run --manifest-path desktop/Cargo.toml from the project root and repeat the preview checks in Carbon's own window.
- See [the roadmap](ROADMAP.md) for milestones. The previous Chromium plan is archived under archive/chromium.
