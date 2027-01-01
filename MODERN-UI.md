# Stable Rust / modern frontend build and local launcher

Baseline: upstream master commit 817de55. The original actor simulation and geometry remain, with compatible patches and a separate storage marker. Rust stable 1.101.0 on Windows GNU and wasm32-unknown-unknown, Node 22+ (tested with Node 26.3.0), modern npm, and an appropriate native linker are sufficient for this checkpoint. The old cargo-web binary, Parcel 1 and historical nightly are not required.

## Build

From the repository root with Rust configured:

    rustup target add wasm32-unknown-unknown
    node repo_scripts/write-version.js
    npm ci --prefix repo_scripts/modern-build --ignore-scripts --no-audit --no-fund
    cargo build --locked --release --target-dir target/stable-build
    node repo_scripts/modern-wasm/build.js
    node repo_scripts/modern-build/build.js cb_browser_ui/target/modern-dist
    node repo_scripts/package-runtime.js target/stable-build/release/citybound.exe cb_browser_ui/target/modern-dist target/manager-runtime-v10-queuefix

On non-Windows platforms omit `.exe`. Set `CITYBOUND_RUST_TOOLCHAIN` if a specific installed stable Rust toolchain is required. Packaging refuses to overwrite a running/existing runtime directory. Use a new directory for later builds. The wrapper validates asset availability and WASM validity; a matching native/WASM version must still be verified by the real E2E tests before use. `CITYBOUND_GITHUB_REPOSITORY` may configure the existing public metadata lookup at build time.

## Main menu and local play

Start the local manager with `node repo_scripts/city-manager/manager.js` and open `http://127.0.0.18:1261/`. On Windows, the latest launcher starts the same local main menu. The manager uses a dedicated loopback address and owns the game process it starts; it does not stop or change other running Citybound servers. Use New city to create a named independent save, Continue or Load to reopen a compatible clean city, and the in-game Main menu button to save and return or save and continue. The manager uses the real native shutdown protocol, not a cosmetic save indicator. Direct Console mode continues to support Ctrl-C for clean shutdown and optional `--run-for-seconds` for disposable tests.

The local save directory is `managed-cities/`, ignored by Git. Keep original city files and independent backups. Do not copy a running mmap save or edit a compatibility marker. Incompatible, unversioned nonempty and unclean cities are protected, not overwritten. Read [RUST-MIGRATION.md](RUST-MIGRATION.md) for limitations.

Environment overrides: `CITYBOUND_RUNTIME` for the verified matching native+UI runtime directory, `CITYBOUND_MANAGED_SAVES` for a dedicated save root, `CITYBOUND_MANAGER_HOST`, `CITYBOUND_MANAGER_PORT`, `CITYBOUND_GAME_PORT` for distinct loopback ports, and `CITYBOUND_SAVE_SCHEMA` matching the executable's exact save schema. Current combined runtime: `citybound-save-schema-10-parking-active-paths-queuefix`. `CITYBOUND_COMPAT_RUNTIME8` and `CITYBOUND_COMPAT_RUNTIME4` optionally point to the exact earlier runtimes; they never migrate or overwrite old saves. The manager and game are private local services, not audited Internet-facing services. Do not bind these to publicly reachable addresses.

## Verification

    node --test repo_scripts/*.test.js
    cargo test --locked --release --test compact_safety
    rustc --test cb_server/save_guard.rs -o target/save-guard-tests
    target/save-guard-tests

Use Playwright Core (set `CITYBOUND_PLAYWRIGHT_PATH`; optionally `CITYBOUND_BROWSER_PATH`) and point tests at the verified binary (`CITYBOUND_SERVER_EXE`) and exact frontend (`CITYBOUND_TEST_DIST`). The real E2E harnesses create isolated test cities under target, use distinct loopback addresses, and exercise the actual native server/browser bridge. The menu E2E uses `CITYBOUND_TEST_MANAGER_RUNTIME` and creates two named disposable cities.

    node repo_scripts/source-e2e.js
    node repo_scripts/road-catalog-e2e.js
    node repo_scripts/road-material-e2e.js
    node repo_scripts/city-manager-e2e.js
    node repo_scripts/direct-build-e2e.js
    node repo_scripts/city-manager-direct-e2e.js
    node repo_scripts/city-menu-settings-e2e.js
    node repo_scripts/camera-direct-e2e.js

Tests intentionally never open a player's city. Existing source E2E includes real road/zoning history, render, UI, GitHub fixture and optional actual public data, and clean restart. Original historic builds should stay separate from the current save schema. Older builds are not automatically migrated.

## Publication

Do not include local saves, runtime builds, caches, private logs, credentials or executable binaries. Review the complete source, preserved licenses, tests, and clear update notes on the feature branch. Select the destination and retain attribution; no publication is implied by these local build instructions.
