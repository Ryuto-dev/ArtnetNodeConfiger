# ArtnetNodeConfiger

macOS 向けオープンソース Art-Net / DMX ノード設定ツール（`ArtNet-DMX4` 対応）。

## 構成

- [docs/protocol.md](docs/protocol.md) — UDP 設定プロトコル仕様書（クリーンルーム実装）
- `crates/artnet-core` — パケットエンコード／デコード、CRC-16/MODBUS、macOS `IP_BOUND_IF` 対応ネットワーク層
- `crates/artnet-cli` — 実機疎通・設定確認・変更用 CLI ツール
- *(予定)* `apps/desktop` — Tauri v2 (Rust + React/TypeScript) 製 macOS GUI アプリ

## 必要環境（macOS）

- Rust (`rustc` / `cargo`)
- macOS Command Line Tools（Xcode 本体は不要）

## クイックスタート（CLI での実機確認）

```bash
# 1. 有効な IPv4 ネットワークインターフェース一覧を表示
cargo run -p artnet-cli -- interfaces

# 2. LAN 上の Art-Net ノードを探索（読み取り専用）
cargo run -p artnet-cli -- discover --debug

# 3. デバイス詳細（基本情報・ネットワーク設定・4ポート設定）を取得（読み取り専用）
cargo run -p artnet-cli -- inspect --debug

# NIC を明示指定する場合（例: en0）
cargo run -p artnet-cli -- inspect --iface en0 --debug
```

## テスト

```bash
cargo test --workspace
```
