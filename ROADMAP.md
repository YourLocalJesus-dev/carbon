# Carbon development roadmap

Keep website compatibility and responsiveness intact as the interface evolves. [Open Carbon](README.md) uses Servo by default. The separate Compatibility launcher uses Microsoft Edge WebView2 with the same Rust toolbar. Test both engines separately and document the differences.

| Phase | Priority | How to check it |
|---|---|---|
| 1 | Rust foundation | Run the terminal reader tests and open a live page |
| 2 | Standalone window | Load, resize, scroll and close an embedded page |
| 3 | Everyday browsing | Test URLs, searches, tabs, back and forward, bookmarks and history |
| 4 | Website compatibility | Repeat real-site tests for CSS, JavaScript, GSAP, Lenis, WebGL, images and YouTube. Record gaps by engine |
| 5 | Input, files and navigation | Exercise clipboard, keyboard shortcuts, popups, dialogs, forms, uploads, downloads, find, stop and error recovery |
| 6 | Media and reliability | Check sound, streaming, video fullscreen, background tabs, session restore and crash recovery |
| 7 | Privacy, performance and accessibility | Verify permission prompts, profile isolation, deletion, resource use, high contrast and keyboard access |
| 8 | Native design | Check native tab selection, sidebar resizing, address and find focus, new tab search, fullscreen and high contrast |
| 9 | Interface simplification | Use a single solid design across both browsers and retain Windows high contrast support |
| 10 | [Release readiness in progress](docs/release.md) | Review isolation, engine updates, signing, notices, installation and removal on clean Windows |

Phase 5 adds local checks for file transfers, forms and text search. Repeat the [local walkthrough](README.md#try-it-locally) when changing file handling. Phase 6 adds [playback and recovery checks](README.md#phase-6--media-and-recovery). The live Compatibility test measures muted YouTube playback and checks fullscreen and background playback. Servo still needs work on streaming and lazy image rendering. Neither build has completed a release security review.

Phase 7 adds named profiles, cleanup controls, keyboard navigation, deferred browser views and optional unloading of background tabs. See the [profile walkthrough](README.md#separate-work-and-personal-browsing) and [CPU and memory results](README.md#cpu-and-memory-benchmark). Both builds passed the local tests and Windows UI Automation checks. Compatibility also passed a forced-colors check. Repeat these measurements after design changes. Include a manual Windows theme and screen reader pass before release.

Phase 8 shares the Windows toolbar, tab strip, collapsible sidebar and illustrated new tab page across both engines. See the [interface guide](README.md#phase-8--native-browser-design).

Both engines now include [local settings and policy pages](README.md#settings-and-customization). Review the preview terms and privacy notice against the final distribution before release.

Phase 10 includes native docked diagnostics, tab search, background close, tab reordering, startup preferences, and a local unsigned Compatibility ZIP with a component list and checksums. Signing, clean-machine verification and distribution review remain open.

Direct power measurements and a manual Windows contrast theme check remain open.
