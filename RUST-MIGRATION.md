# Stable Rust migration — verified development checkpoint

Citybound now compiles and runs on stable Rust **1.101.0** (2026-12-22). Both the native Windows simulation and the actual browser WebAssembly compile without `RUSTC_BOOTSTRAP`, historical nightly features or the cargo-web executable. This is a working continuation, not a memory-safety certification or a finished rewrite of the actor engine.

## Completed

- Retained original actor simulation, geometry, projects, economy, camera and renderer. Original authorship and AGPL-3.0 licensing are preserved.
- Vendored the licensed `compact` 0.2.16, `kay` 0.5.1, `chunky` 0.3.7, `kay_codegen` 0.3.10 and `stdweb` 0.4.20 sources with narrowly scoped compatibility corrections. Removed unstable specialization and unsupported feature gates, replaced uninitialized storage and unsafe field-layout assumptions, and preserved `Compact` relative-pointer safety in tested operations.
- Fixed a reproducible browser allocator failure: stdweb allocated `length` bytes but reconstructed a `Vec` with `length + 1` capacity. Exact allocation/deallocation length is now preserved. Empty slices use valid aligned pointers.
- Explicitly pack mesh/instance attributes in shader order rather than reinterpreting Rust struct layout. Restored actual curved roads, houses, trees and natural traffic rendering on the modern compiler.
- Direct stable `cargo rustc` builds the existing stdweb WASM exports. `repo_scripts/modern-wasm` validates the generated snippet imports and export metadata, then builds a compatible JS bridge; no historical cargo-web executable is needed.
- Removed the persisted process-local configuration watcher pointer that caused the clean-reopen crash. Guard every city with an exclusive OS lock, schema marker and unclean-run marker. The server supports an opt-in managed stdin shutdown, used by the local launcher for actual saving.
- Verified native/browser rendering, real road catalog of six lane layouts, asphalt/gravel/dirt material geometry, actual control-point drags, and exact saved gesture IDs/materials on reopen. A local manager creates separately named cities, cleanly saves/stops them, and reloads them; tested save-and-continue also recovered the same road.

## Remaining technical work

- Modernize remaining server and transitive dependencies in small verified groups (HTTP, CLI, serialization, random number generation and geometry). The old compatible versions remain pinned for the current working build; some legacy crates emit future-compatibility warnings. Updating all transitive crates, Rust edition and React/Ant Design major versions is not yet complete.
- Audit the native mmap actor storage/routing and unsafe memory operations, including stress, alignment, allocator and network protocol compatibility. A passing build is not a security or memory-safety certification.
- Define a portable logical snapshot/export and actual migration before opening legacy actor layouts with a new schema. Existing worlds are deliberately refused by incompatible executables. Keep matching verified runtime versions and original save files; never bypass the guard by manually editing a schema marker.
- Consider a maintained wasm-bindgen or equivalent modernization as a distinct migration, preserving every planning/inspection/renderer function. The present compatible stable stdweb bridge is intentionally small, validated and reproducible.
- Repeat Windows, Linux and macOS build/run tests, verify long-running and multiplayer/load stability, power-loss recovery and deterministic simulations before claiming a public stable release.
