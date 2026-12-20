# Upstream compatibility matrix

Initial review covers Chromium build requirements, version and DEPS plus five upstream README files. Links pin the inspected snapshots. No fork patches have been imported or compiled.

| Project | Evidence and use | Compatibility decision |
|---|---|---|
| [Chromium](https://chromium.googlesource.com/chromium/src/+/d5259508ce2741a8a95a777bc5322901f84ffbf2/) | Windows Stable 159.0.8154.113 | Sole browser foundation. Local toolchain pending. |
| [Ungoogled Chromium](https://github.com/ungoogled-software/ungoogled-chromium/tree/f14b2da7fafc8546ae2b303fcbb5df360ecb04a3) | Google service removal | Reference only. Map each service to security and compatibility dependencies first. |
| [Thorium](https://github.com/Alex313031/Thorium/tree/35c3be985c8101de323fdbc63ab462d3b48f41f3) | Chromium optimization fork | Reference only. Benchmark flags individually and preserve minimum CPU support. |
| [Cromite](https://github.com/uazo/cromite/tree/3724efc6ede3d2d94611c1fe71d1b090ebbb40a7) | Built-in blocking and privacy | Reference only. Check Windows support and network lifecycle before adapting ideas. |
| [Brave Core](https://github.com/brave/brave-core/tree/732a95308cecf0b24b55916aaf244a28a9e23069) | Chromium customization APIs and scripts | Reference only. Evaluate filtering boundaries separately from build system. |
| [Servo](https://github.com/servo/servo/tree/ab65dadcd50cef6b62241ff6878dcf343f465a81) | Rust browser engineering | Reference only. Evaluate ownership patterns under Chromium GN and its Rust toolchain. |

License, attribution, advisory, source-level compatibility and maintenance reviews remain open before reuse. Reference-only entries add no shipped code. Chromium license inventory and notices must be generated from the checkout.
