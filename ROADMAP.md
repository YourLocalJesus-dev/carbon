# Carbon development roadmap

Build the browser application in Rust. Prefer Servo as an embedded engine, subject to the Windows trial. Keep an explicit record of non-Rust dependencies and review licensing, update cadence, isolation and resource costs before distribution.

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

Phase 1 is a development tool. Phase 3 is the first graphical product milestone. Use engine-provided history and navigation events once embedded. Do not duplicate the terminal history stack in the graphical browser. If the engine trial fails, record the exact gaps and revisit the engine choice before designing the interface.
