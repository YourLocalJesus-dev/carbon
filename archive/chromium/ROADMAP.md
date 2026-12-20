# Carbon development roadmap

The first product milestone is a Windows browser you can use for a real browsing session by the end of Phase 3. Design starts in Phase 4. Each subsequent phase ships a runnable build and keeps the MVP tests passing.

This plan sequences the Carbon engineering reference specification. All phases are planned. The proposed MVP is an internal test build. Public distribution comes in Phase 10.

## 1. Establish the Chromium baseline

- Inspect the Windows build environment, select and pin a compatible Chromium revision, and document a repeatable build.
- Review Chromium, Ungoogled Chromium, Thorium, Cromite, Brave Core and Servo. Build a compatibility matrix for the specification's references, distinguishing techniques worth studying from code worth adopting.
- Build unmodified Chromium. Record the machine, build flags and repeatable workloads for cold launch, idle, scrolling, video and a fixed set of tabs. Capture local Perfetto traces.

**Pass when** a clean checkout builds and launches, and the baseline report contains measured results and any gaps.

## 2. Launch the first Carbon build

- Create a maintainable patch set on the pinned upstream revision. Give Carbon its own executable identity and profile directory. Retain Chromium's native interface.
- Preserve sandboxing, process isolation, certificate checks and permission prompts. Review background services and disable unwanted reporting without disrupting security updates.
- Add build and launch smoke tests.

**Pass when** Carbon opens alongside stock Chromium, loads an HTTPS page, refuses an invalid certificate by default and reopens with its own profile intact.

## 3. Deliver the working browser MVP

Keep existing Chromium features wherever they meet these needs. Fix fork-specific regressions before starting visual work.

- Support URL entry, search, back, forward, reload, multiple tabs and windows, bookmarks, history, downloads and settings.
- Verify sign-in to a test website, media playback, private browsing, clearing site data and optional session restore.
- Package a runnable Windows test build with launch instructions, known limitations and a repeatable smoke test.

**Pass when** a tester can launch Carbon without a development environment, search, open a result in a second tab, play video, bookmark a page, download a file and restart. With restore enabled, normal tabs and bookmarks return. Private history stays absent after all private windows close.

**Scope boundary** — The MVP uses Chromium's existing privacy controls and native styling. Carbon filtering, adaptive glass and measured resource improvements are later release requirements.

## 4. Design the native browser experience

- Use the working MVP to map navigation, tab management, downloads, site privacy controls and settings. Define horizontal tabs, a vertical sidebar and command palette behavior.
- Specify typography, spacing, icons, color, focus indicators, hover and pressed states, light and dark themes, high contrast and reduced motion.
- Implement the first static design in Chromium Views. Start with the omnibox and tab strip. Cover narrow windows, long titles, keyboard navigation and mixed display scaling.

**Pass when** the redesigned build completes the MVP workflow using only the keyboard and all controls remain readable with transparency disabled.

## 5. Prove the Carbon Glass Engine

- Evaluate liquid-rust and the additional rendering references in specification section 3. Prototype a single material independently and compare it with supported Windows composition and Chromium's existing graphics stack.
- Define radius, opacity, tint, blur, refraction, edge lighting, shadow, motion duration, damping and quality controls.
- Benchmark the same omnibox interaction with static and live materials. Measure frame time, GPU memory, CPU/GPU activity and idle wakeups. Integrate the lowest-cost suitable approach into the live omnibox behind a flag.

**Pass when** the omnibox remains editable and readable, idle effects stop rendering, and traces support the integration choice. Keep Static as the default if live rendering misses the agreed budget.

## 6. Complete adaptive glass and Windows integration

- Implement Full with shared blur and refraction, Lite with cached lower-resolution effects, and Static without live sampling. Adapt to power, hardware, memory pressure and measured frame times. Provide manual overrides and respect accessibility preferences.
- Apply materials to tabs, groups, sidebar, menus, command palette, downloads, settings and dialogs. Prepare the privacy panel for Phase 7.
- Integrate supported DWM materials, native window controls, theme changes and DPI handling. Reuse textures and avoid redundant GPU devices, swapchains and readbacks.

**Pass when** switching profiles, monitors, themes and power states preserves interaction and focus. Verify idle traces and confirm Static works without live blur.

## 7. Ship native privacy controls and the first Rust subsystem

- Inspect Chromium's GN and Rust support, review cxx and evaluate adblock-rust against existing mechanisms. Use a reviewed Rust rule matcher as the first subsystem if approved. Otherwise select a bounded Rust task such as local rule parsing.
- Document ownership, unsafe invariants and FFI costs. Integrate filtering with Chromium's request lifecycle while preserving certificate validation and process boundaries.
- Add licensed local lists, ad and tracker blocking, compatible cosmetic rules, per-site exceptions and local counts in the site privacy panel.

**Pass when** controlled pages demonstrate blocked and allowed requests, a site exception restores expected content, preferences survive restart and diagnostics stay local. Record compatibility and matching overhead.

## 8. Optimize memory, power and responsiveness

- Compare the complete build with Phase 1 and the MVP under identical workloads. Locate costs in tabs, caches, background work, filtering and graphics.
- Tune inactive tab handling, memory budgets and task scheduling using Chromium facilities first. Protect active media and unsaved work. Evaluate the optional libraries in section 8 only for measured bottlenecks.
- Measure startup, allocations, fragmentation, peak memory, threads, wakeups, CPU, GPU, GPU memory, frame times, cache efficiency and FFI overhead. Use isolated Rust benchmarks where helpful.

**Pass when** repeated runs show a documented improvement in a targeted workload, other metrics stay within agreed limits and restoring inactive tabs preserves user work.

## 9. Validate a release candidate

- Run the MVP suite plus representative web apps, forms, media, downloads, permissions, accessibility, crash recovery, filtering exceptions and all glass profiles.
- Test supported Windows configurations, including integrated graphics, battery power and low memory. Review privacy defaults, sandboxing and certificate handling.
- Rehearse an upstream security update, rebuild and rerun regression tests. Reconcile dependency records, notices and the software bill of materials.

**Pass when** all release-blocking defects are resolved, the update rehearsal succeeds and the test report identifies hardware coverage, remaining limitations and actual benchmark results.

## 10. Package and release Carbon for Windows

- Produce a signed Windows installer and browser executable. Verify default-browser registration, clean installation, upgrades, uninstall behavior and profile preservation.
- Verify authenticated updates, recovery from interrupted updates and a tested rollback procedure. Document how upstream security fixes will be delivered.
- Bundle notices, checksums, release notes, build instructions and measured performance results.

**Pass when** a clean Windows machine can install, browse, use native privacy controls, switch glass profiles and update successfully. Release only after signing and update infrastructure are ready.

## Rules for every phase

1. Resolve tradeoffs in this order — security, privacy, web compatibility, resource use, responsiveness, visual quality and Rust coverage.
2. Before adding code from an external project, apply the full admission review in sections 10–12. Check source, build scripts, license, advisories, maintenance, transitive dependencies, toolchain fit, binary size and measured overhead against Chromium's implementation.
3. Start OPEN_SOURCE.md and DEPENDENCIES.md in Phase 1. Record URLs, roles, revisions, integration, licenses, attribution, security, maintenance and estimated versus measured costs. Maintain checksums, vendoring records, decision records and an updated software bill of materials.
4. Set performance limits from baseline measurements before evaluating changes. Keep diagnostics local and limited in release builds. Record each build revision, test evidence, regressions and blockers. Mark missing measurements as untested.
