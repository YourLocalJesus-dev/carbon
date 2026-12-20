# Carbon development roadmap

Phases 1 through 3 are implemented on this Windows PC. Phase 4 adds native glass-inspired controls, a collapsible sidebar and an illustrated start page. Carbon embeds Servo 0.9.0 in its own Rust window. See the [run instructions and motion test](README.md). Review licensing, update cadence, isolation and resource costs before distribution.

| Phase | Work | Exit test |
|---|---|---|
| 1. Rust foundation | Terminal reader, URL handling, link selection and history | Run tests and navigate a live HTTPS page |
| 2. Engine trial | Embed Servo in a native Windows window, connect event loop, input, repaint and resize | Render local CSS and JavaScript fixtures and a live page, navigate links and exit cleanly. Record build cost, compatibility gaps and isolation limitations |
| 3. Working graphical MVP | Basic address bar, search, tabs, navigation, reload, errors, bookmarks and history | Browse two sites, switch tabs, go back and reopen a saved bookmark after restart |
| 4. Native design | Define typography, controls, tab layout, sidebar, keyboard focus, contrast and scaling | Complete MVP flows with keyboard and high contrast on two display scales |
| 5. Glass prototype | Test one omnibox material against a static control | Record frame time, GPU memory and idle load. Disable effects when idle |
| 6. Adaptive interface | Extend Full, Lite and Static materials across browser controls | Change power state, theme and manual quality setting without losing focus |
| 7. Privacy and profiles | Permissions, storage isolation, private sessions, local filtering and exceptions | Verify data deletion, private session cleanup, allowed and blocked requests |
| 8. Compatibility and performance | Downloads, forms, media, session restore and inactive tab policies | Publish repeatable site and resource results with known gaps |
| 9. Release readiness | Validate sandbox, origin boundaries, certificate handling, accessibility, crash recovery and dependency updates | Resolve release blockers and rehearse an engine security update |
| 10. Windows release | Sign packages, ship notices and verify update and recovery paths | Install, upgrade and uninstall on a clean Windows machine |

Phase 1 remains a separate terminal tool. Phase 3 uses Servo's per-tab navigation history. The local History menu stores a separate list of recent visits across tabs.

Phase 4 checks cover active-tab rendering at 100% and 150% scale, including the high-contrast paint path. Full keyboard and high-contrast walkthroughs on both display scales remain open. The early Phase 8 work enables WebGL 2 and GStreamer. Follow up on MediaSource, YouTube playback and missing images on TechFoundry.
