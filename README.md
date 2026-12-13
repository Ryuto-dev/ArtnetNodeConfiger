# ArtnetNodeConfiger

macOS 向けオープンソース Art-Net / DMX ノード設定ツール（`ArtNet-DMX4` 対応）。

## 構成

- [docs/protocol.md](docs/protocol.md) — UDP 設定プロトコル仕様書（クリーンルーム実装）
- `crates/artnet-core` — パケットエンコード／デコード、CRC-16/MODBUS、macOS `IP_BOUND_IF` 対応ネットワーク層
- `crates/artnet-cli` — 実機疎通・設定確認・変更用 CLI ツール
- `apps/desktop` — Tauri v2 (Rust + React / TypeScript) 製 macOS GUI アプリ

## 必要環境（macOS）

- Rust (`rustc` / `cargo`)
- Node.js (`node` / `npm`)
- macOS Command Line Tools（Xcode 本体は不要）

## デスクトップアプリ（GUI）のビルドと起動

```bash
cd apps/desktop
npm install

# 開発モードで起動
npm run tauri dev

# macOS .app バンドルをビルド（target/release/bundle/macos/ArtNet Node Configer.app）
npm run tauri build -- --bundles app
```

初回起動時に macOS の **「ローカルネットワーク」権限許可ダイアログ** が表示された場合は **許可** してください。

## CLI での確認（読み取り専用）

```bash
# 1. 有効な IPv4 ネットワークインターフェース一覧を表示
cargo run -p artnet-cli -- interfaces

# 2. LAN 上の Art-Net ノードを探索
cargo run -p artnet-cli -- discover --debug

# 3. デバイス詳細（基本情報・ネットワーク設定・4ポート設定）を取得
cargo run -p artnet-cli -- inspect --debug
```

## テスト

```bash
cargo test --workspace
```
