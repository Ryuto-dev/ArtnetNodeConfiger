# ArtnetNodeConfiger

An open-source macOS native configuration utility and CLI for Art-Net / DMX Ethernet nodes (`ArtNet-DMX1`, `ArtNet-DMX2`, `ArtNet-DMX4`, `ArtNet-DMX8`, `ArtNet-DMX-EM`, `ArtNet-RDM-EM`), built with **Rust + Tauri v2 + React/TypeScript** (no `Xcode.app` required).

> 日本語の概要は後半（[日本語ガイド](#日本語ガイド)）をご覧ください。

---

## Features

- **Full LAN Discovery & Configuration**
  - Broadcast Search (`Search` + `Stop`) with macOS `IP_BOUND_IF` interface selection
  - Direct Unicast `IP Search`
  - Read & write **Basic Information**, **Basic Settings** (Device Name, DMX Hold Time, Display Hold Time, RDM Enable on RDM-EM, IP Modes: `2.x.x.x Auto`, `10.x.x.x Auto`, `DHCP`, `Custom IP`, NodeB network on `ArtNet-DMX8`), and **DMX Ports** (`NodeA` 1–4 + `NodeB` 5–8 on `ArtNet-DMX8`)
  - `Apply & Commit` (`0x7E`), `Factory Reset` (`0x7F`), `Revert`, `Reload`, `Web Config` browser launch, and JSON `Import` / `Export`
- **IP Lockout / Brick Prevention**
  - Contiguous CIDR subnet mask (`/1–/30`), network/broadcast address, gateway-in-subnet, host NIC IP collision, and NodeA/NodeB collision checks
  - Cross-subnet & DHCP warnings with **recommended Mac NIC IP** hints
  - **Automatic local JSON backups** before IP changes or factory resets (restorable from the `Backups` dialog)
  - Post-commit reboot reachability verification
- **Bilingual UI**: English (default) and Japanese (`EN` / `日本語` switcher)

---

## Repository Layout

- [docs/protocol.md](docs/protocol.md) — Clean-room wire protocol specification (UDP `63879` / `8004`, CRC-16/MODBUS)
- `crates/artnet-core` — Protocol encoder/decoder, IP safety validator, macOS `IP_BOUND_IF` UDP transport, and E2E mock-node tests
- `crates/artnet-cli` — Read/write CLI for diagnostics and automation
- `apps/desktop` — Tauri v2 + React/TypeScript macOS desktop application

---

## Quick Start (macOS)

Prerequisites: `rustc` / `cargo`, `node` / `npm`, and macOS Command Line Tools (`xcode-select --install`).

### Desktop App

```bash
cd apps/desktop
npm install

# Run in development mode
npm run tauri dev

# Build & ad-hoc sign ArtNet Node Configer.app (binds Info.plist for Local Network Privacy)
npm run build:mac
```

Open the built bundle:

```bash
open "target/release/bundle/macos/ArtNet Node Configer.app"
```

When macOS prompts for **Local Network** access on first launch, click **Allow**.

### CLI

```bash
# List active IPv4 network interfaces
cargo run -p artnet-cli -- interfaces

# Discover nodes (read-only)
cargo run -p artnet-cli -- discover --debug

# Inspect Basic Info, Basic Settings, and DMX Ports (read-only)
cargo run -p artnet-cli -- inspect --debug
```

### Tests & Lint

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

---

## 日本語ガイド

`ArtNet-DMX4` をはじめとする Art-Net/DMX ノード向けの設定ツール（macOS 対応・MIT ライセンス）です。

- **UI 言語**: デフォルトは英語（`EN`）、右上の切替ボタンで **日本語（`日本語`）** に切り替えられます。
- **IP 詰み防止機能**:
  - 不正なサブネットマスク、ネットワーク/ブロードキャストアドレス、サブネット外ゲートウェイ、Mac 側 NIC との IP 重複を書き込み前にブロックします。
  - 別サブネットへ変更する場合は確認ダイアログと **Mac 側に設定すべき推奨 IP** を表示し、適用前・工場出荷時リセット前に自動でローカルへ JSON バックアップを保存します（`バックアップ` ボタンからいつでも復元可能）。
- **macOS ローカルネットワーク権限**: `npm run build:mac` でビルドすると `Info.plist` の `NSLocalNetworkUsageDescription` がコード署名にバインドされます。初回起動時の権限ダイアログは **「許可」** してください。

## License

[MIT](LICENSE)
