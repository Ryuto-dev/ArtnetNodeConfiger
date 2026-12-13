# Contributing to ArtnetNodeConfiger

Thank you for your interest in contributing to **ArtnetNodeConfiger**!

## Clean-Room Policy

This repository is strictly clean-room open-source software:
- Do **not** commit proprietary binaries, disassembled code dumps, or copyrighted vendor documentation.
- Do **not** commit personal MAC addresses, local network logs, or environment-specific IP dumps.
- Protocol behavior must be documented in [docs/protocol.md](docs/protocol.md) and covered by unit or mock-node integration tests.

## Development Prerequisites (macOS)

- Rust toolchain (`rustc` / `cargo`)
- Node.js 20+ (`node` / `npm`)
- macOS Command Line Tools (`xcode-select --install`; full `Xcode.app` is **not** required)

## Running Checks & Tests

```bash
# 1. Formatting and lint checks
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# 2. Core unit, IP safety validation, and localhost E2E mock-node tests
cargo test --workspace

# 3. Frontend typecheck & production build
cd apps/desktop
npm ci
npm run build
```

## Building the macOS `.app` Bundle

```bash
cd apps/desktop
npm run build:mac
```

`build:mac` runs `tauri build --bundles app` and binds `Info.plist` (`NSLocalNetworkUsageDescription`) into the bundle signature with `codesign`.
