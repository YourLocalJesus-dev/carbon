# Dependency register

The [upstream matrix](OPEN_SOURCE.md) records revisions and roles. Chromium is pinned in tools/baseline.ps1. Its transitive inventory, checksums, licenses and baseline costs await checkout. No additional runtime library has been admitted.

| Candidates | Proposed role | Decision pending |
|---|---|---|
| liquid-rust, liquid-glass-rs, iced_glass, egui-glass, rust-glass, liquid-glass | Rendering references | Compare techniques with native materials in Phase 5 |
| wgpu, vello, rust-skia, windows-rs, window-vibrancy | Graphics and platform references | Compare against existing Chromium compositor and Windows APIs |
| cxx, adblock-rust | Rust bridge and filtering candidates | Inspect existing GN support, FFI costs and list licensing |
| sysinfo, rayon, crossbeam, rust-smallvec, moka, BLAKE3, zstd-rs | Optional resource libraries | Require measured bottleneck and comparison with Chromium |
| Perfetto, tracing, criterion.rs, cargo-deny | Diagnostics and development tools | Prefer built-in tracing. Review standalone tools before installation |

For each candidate record URL, revision, checksum, license and notices, integration method, maintenance, advisories, transitive graph, build scripts, Rust compatibility, estimated and measured CPU, memory and binary costs. Require an architectural decision for substantial additions. Update the bill of materials and change log on admission.
