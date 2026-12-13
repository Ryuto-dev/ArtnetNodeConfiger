<div align="center">

<img src="docs/assets/banner.png" alt="ArtnetNodeConfiger Banner" width="100%" />

# ArtnetNodeConfiger

**Open-source macOS native configuration utility & CLI for Art-Net / DMX Ethernet nodes**

Built with **Rust + Tauri v2 + React/TypeScript** — lightweight, memory-safe, bilingual (`EN` / `日本語`), and builds without `Xcode.app`.

[![CI](https://github.com/Ryuto-dev/ArtnetNodeConfiger/actions/workflows/ci.yml/badge.svg)](https://github.com/Ryuto-dev/ArtnetNodeConfiger/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Ryuto-dev/ArtnetNodeConfiger?display_name=tag&color=2563eb)](https://github.com/Ryuto-dev/ArtnetNodeConfiger/releases/latest)
[![Platform](https://img.shields.io/badge/platform-macOS%20(Apple%20Silicon%20%2F%20Intel)-000000?logo=apple&logoColor=white)](#installation-macos)
[![Rust](https://img.shields.io/badge/Rust-artnet--core-dea584?logo=rust&logoColor=white)](#architecture--protocol)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)](#build-from-source-no-xcodeapp-required)
[![React + TypeScript](https://img.shields.io/badge/React-TypeScript-3178C6?logo=typescript&logoColor=white)](#build-from-source-no-xcodeapp-required)
[![License: MIT](https://img.shields.io/badge/license-MIT-22c55e)](LICENSE)

[Features](#features--supported-models) ·
[Screenshots](#screenshots) ·
[Installation](#installation-macos) ·
[IP Safety](#ip-lockout-prevention) ·
[CLI](#cli-artnet-cli) ·
[日本語ガイド](#日本語ガイド)

</div>

---

## Overview

**ArtnetNodeConfiger** is a clean-room macOS replacement for legacy Windows-only Art-Net/DMX Ethernet node configuration tools. It gives lighting engineers and stage technicians a fast, native desktop GUI and diagnostic CLI over Ethernet / USB-Ethernet adapters (such as ASIX `AX88179A`) — with built-in safeguards so you never accidentally lock yourself out of a node via a bad IP change.

---

## Features & Supported Models

### Key Capabilities

- **Interface-Bound LAN Discovery (`IP_BOUND_IF`)**: Broadcast search (`Search` + cancelable `Stop`) pinned to your selected macOS network interface, plus direct unicast `IP Search`.
- **Full Parameter Editing**:
  - **Device Info**: Model, MAC, Serial Number, Firmware, Hardware Version, Module Name.
  - **Basic Settings**: Device Name, DMX Hold Time, Display Hold Time, RDM Enable (`ArtNet-RDM-EM`), IP Modes (`2.x.x.x Auto`, `10.x.x.x Auto`, `DHCP`, `Custom IP`), and `NodeB` network config (`ArtNet-DMX8`).
  - **DMX Ports**: Mode (`Output` / `Input`), Universe (`0–255` with `SubNet-Universe` hex display), Refresh Rate (`10–40 Hz`), Merge Mode (`OFF` / `HTP` / `LTP` / `BACKUP`), and Unicast destination IP.
- **Node Operations**: `Apply & Commit` (`0x7E`), `Factory Reset` (`0x7F`), `Revert`, `Reload`, `Web Config` (opens `http://<device-ip>` in your browser), and JSON `Import` / `Export`.
- **IP Lockout / Brick Prevention**: Pre-write validation, cross-subnet NIC IP recommendations, automatic local JSON backups before risky writes, and post-reboot reachability verification.
- **Bilingual UI**: English (default) and Japanese (`EN` / `日本語` instant header switcher, saved locally).

### Supported Models

| Model | NodeA DMX Ports | NodeB DMX Ports | RDM Support | Status |
| :--- | :---: | :---: | :---: | :--- |
| `ArtNet-DMX1` | 1 | — | — | Supported |
| `ArtNet-DMX2` | 2 | — | — | Supported |
| `ArtNet-DMX4` | 4 | — | — | Verified on Hardware |
| `ArtNet-DMX8` | 4 | 4 (Ports 5–8) | — | Supported (E2E Tested) |
| `ArtNet-DMX-EM` | 1 | — | — | Supported |
| `ArtNet-RDM-EM` | 1 | — | Yes | Supported |

---

## Screenshots

### Basic Settings & Live Activity Log (English Default)
<p align="center">
  <img src="docs/assets/screenshot-basic-en.png" alt="ArtnetNodeConfiger Basic Settings and Activity Log (English)" width="92%" />
</p>

### DMX Port Configuration Grid (日本語 / Japanese UI)
<p align="center">
  <img src="docs/assets/screenshot-ports-ja.png" alt="ArtnetNodeConfiger DMX Ports Configuration in Japanese" width="92%" />
</p>

### IP Change Safety Confirmation & Cross-Subnet Guard
<p align="center">
  <img src="docs/assets/screenshot-ip-safety.png" alt="ArtnetNodeConfiger IP Safety Confirmation Modal" width="92%" />
</p>

---

## Installation (macOS)

### 1. Download Prebuilt `.dmg` (Recommended)

1. Download the latest `.dmg` from [**GitHub Releases**](https://github.com/Ryuto-dev/ArtnetNodeConfiger/releases/latest) (e.g., `ArtNet-Node-Configer-v0.1.0-macos-arm64.dmg`).
2. Open the `.dmg` and drag **ArtNet Node Configer.app** into your **Applications** folder.
3. **First-launch Gatekeeper note** (this open-source release is ad-hoc signed without a paid Apple Developer ID certificate):
   - If macOS shows *"cannot be opened because Apple cannot check it for malicious software"* or *"damaged and can't be opened"*, clear the quarantine attribute in Terminal:
     ```bash
     xattr -cr "/Applications/ArtNet Node Configer.app"
     ```
     *(Alternatively, Right-Click the app → **Open**, or allow it via **System Settings → Privacy & Security → Open Anyway**.)*
4. **macOS Local Network permission**:
   - On first launch / Search, macOS prompts for **Local Network** access — click **Allow** so UDP discovery packets can reach your wired/wireless DMX node.
   - You can verify this anytime in **System Settings → Privacy & Security → Local Network**.

---

### 2. Build from Source (No `Xcode.app` Required)

Only lightweight macOS Command Line Tools are needed — full Xcode is **not** required.

**Prerequisites:**
- macOS Command Line Tools: `xcode-select --install`
- [Rust](https://rustup.rs/) (`rustc` / `cargo`)
- [Node.js](https://nodejs.org/) (`node` / `npm`)

```bash
git clone https://github.com/Ryuto-dev/ArtnetNodeConfiger.git
cd ArtnetNodeConfiger

cd apps/desktop
npm install

# Optional: run in hot-reload dev mode
npm run tauri dev

# Build and ad-hoc sign ArtNet Node Configer.app (binds Info.plist for Local Network Privacy)
npm run build:mac
```

Launch the built `.app` bundle from the repository root:

```bash
open "target/release/bundle/macos/ArtNet Node Configer.app"
```

> **Note on `npm run build:mac`:** Always use `build:mac` rather than raw `tauri build` so `codesign --force --deep --sign -` binds `Info.plist` (`NSLocalNetworkUsageDescription`) and the bundle identifier (`io.github.ryuto-dev.artnet-node-configer`). Without a bound `Info.plist`, macOS 15+ Local Network Privacy may silently drop UDP packets.

---

### 3. CLI (`artnet-cli`)

You can inspect and configure nodes directly from `Terminal.app` for diagnostics or scripting:

```bash
# List active IPv4 network interfaces
cargo run -p artnet-cli -- interfaces

# Discover nodes (read-only, optional interface binding + packet hex dump)
cargo run -p artnet-cli -- discover --iface en4 --debug

# Inspect Basic Info, Basic Settings, and DMX Ports (read-only)
cargo run -p artnet-cli -- inspect --iface en4 --debug

# Open device web configuration page
cargo run -p artnet-cli -- web-url --ip 2.100.10.1

# Update Basic Settings or a DMX Port (with IP safety checks)
cargo run -p artnet-cli -- set-basic --ip 2.100.10.1 --name "FOH-Node" --apply
cargo run -p artnet-cli -- set-port --ip 2.100.10.1 --port 1 --universe 0 --rate 35 --apply

# Factory reset (safe unless --confirm is passed)
cargo run -p artnet-cli -- reset --ip 2.100.10.1 --confirm
```

> **Tip:** Run CLI commands from macOS `Terminal.app` or iTerm2 so they inherit Local Network access. Non-GUI background runners without macOS Local Network TCC permission may encounter `No route to host (os error 65)`.

---

## IP Lockout Prevention

Misconfiguring a node's IP or subnet mask over Ethernet can easily make a stage node unreachable mid-show. ArtnetNodeConfiger protects against this at every stage:

1. **Pre-write Blocking Validation**: Rejects non-contiguous subnet masks (outside `/1–/30`), network/broadcast host addresses, out-of-subnet gateways, host Mac NIC IP collisions, and `NodeA` / `NodeB` collisions before any UDP packet is sent.
2. **Cross-Subnet & DHCP Guidance**: When changing a node into a different subnet, displays a `Before → After` confirmation modal with the **recommended IP/subnet to assign to your Mac interface** after reboot.
3. **Automatic JSON Backups**: Automatically saves a timestamped JSON snapshot to your local App Data `backups/` directory prior to every IP change or factory reset, restorable via the **Backups** modal.
4. **Post-Commit Reachability Check**: Probes the node after reboot and reports whether it came back online at the expected address.

---

## Architecture & Protocol

- [docs/protocol.md](docs/protocol.md) — Clean-room UDP protocol specification (destination port `63879` / `0xF987`, discovery source port `8004` / `0x1F44`, CRC-16/MODBUS big-endian checksum, opcodes `0x01`–`0x96`, `0x7E`, `0x7F`).
- [`crates/artnet-core`](crates/artnet-core) — Binary codec, IP safety validator, macOS `IP_BOUND_IF` / `SO_REUSEPORT` UDP transport, and mock-node E2E integration tests.
- [`crates/artnet-cli`](crates/artnet-cli) — Command-line inspection and configuration binary.
- [`apps/desktop`](apps/desktop) — Tauri v2 desktop wrapper (`src-tauri`) + React/TypeScript frontend (`src`).

### Running Tests & Lint

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

---

## Contributing & Security

- Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines and clean-room rules.
- To report a security issue responsibly, see [SECURITY.md](SECURITY.md).

---

## 日本語ガイド

**ArtnetNodeConfiger** は、Windows 向けユーティリティに依存していた Art-Net / DMX イーサネットノード（`ArtNet-DMX1` / `DMX2` / `DMX4` / `DMX8` / `DMX-EM` / `RDM-EM`）の設定を macOS 上で完結させるためのオープンソース（MIT ライセンス）設定アプリ ＆ CLI です。

### 主な特徴

- **Xcode 本体不要でビルド可能**: macOS Command Line Tools と Rust + Node.js だけで動作・ビルドできます。
- **日英バイリンガル UI**: デフォルトは英語（`EN`）ですが、画面右上の `日本語` ボタンで即座に日本語 UI へ切り替えられます（設定は自動保存）。
- **完全な設定機能**:
  - NIC 指定ブロードキャスト検索（キャンセル可能な `検索 / 停止`）・`IP 指定検索`
  - デバイス名、DMX ホールド時間、ディスプレイ消灯時間、RDM 有効化（`ArtNet-RDM-EM`）、IP モード（`2.x Auto` / `10.x Auto` / `DHCP` / `カスタム IP`）、`NodeB` ネットワーク（`ArtNet-DMX8`）
  - 各 DMX ポート設定（出力/入力、Universe `0–255` & Hex 表示、リフレッシュ率 `10–40 Hz`、マージ方式、ユニキャスト IP）
  - `適用して再起動`、`工場出荷時リセット`、`JSON インポート/エクスポート`、`Web 設定画面を開く`
- **IP 詰み防止機能**:
  - 不正なサブネットマスク、ネットワーク/ブロードキャストアドレス、サブネット外ゲートウェイ、Mac 側 NIC との IP 重複を書き込み前にブロックします。
  - 別サブネットへ変更する際は確認ダイアログとともに **Mac 側へ設定すべき推奨 IP** を提示します。
  - IP 変更や工場出荷時リセットの前には、ローカルの `backups/` フォルダへ自動で JSON スナップショットを保存し、`バックアップ` ダイアログからいつでも復元できます。

### インストール方法（`.dmg` から導入する場合）

1. [**GitHub Releases**](https://github.com/Ryuto-dev/ArtnetNodeConfiger/releases/latest) から最新の `.dmg`（例: `ArtNet-Node-Configer-v0.1.0-macos-arm64.dmg`）をダウンロードします。
2. `.dmg` を開き、`ArtNet Node Configer.app` を **アプリケーション（Applications）** フォルダへドラッグ＆ドロップします。
3. **初回起動時の Gatekeeper 解除**（Apple Developer ID なしのオープンソースビルドのため）:
   - 「開発元を検証できないため開けません」や「壊れているため開けません」と表示された場合は、ターミナルで以下を実行してください:
     ```bash
     xattr -cr "/Applications/ArtNet Node Configer.app"
     ```
     *（またはアプリを右クリック → **開く**、もしくは **システム設定 → プライバシーとセキュリティ → このまま開く** から許可できます）*
4. **ローカルネットワーク権限の許可**:
   - 初回起動時（または検索時）に「ローカルネットワーク上のデバイスの検索および接続」を求められたら **「許可」** をクリックしてください（設定は **システム設定 → プライバシーとセキュリティ → ローカルネットワーク** で確認できます）。

### ソースからビルドする方法

```bash
git clone https://github.com/Ryuto-dev/ArtnetNodeConfiger.git
cd ArtnetNodeConfiger/apps/desktop
npm install
npm run build:mac
cd ../..
open "target/release/bundle/macos/ArtNet Node Configer.app"
```

---

## License

[MIT](LICENSE)
