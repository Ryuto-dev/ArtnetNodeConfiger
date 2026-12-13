# ArtNet-DMX Node Configuration Wire Protocol Specification

このドキュメントは、`ArtNet-DMX4` をはじめとする互換 Art-Net/DMX ノードの LAN 設定プロトコルを、クリーンルーム方式で整理した技術仕様書です。

---

## 1. トランスポートとネットワーク設計

- **プロトコル**: UDP over IPv4
- **宛先ポート**: **`63879`** (`0xF987`)
- **探索 (Broadcast Search) の送信元ポート**:
  - ローカル UDP ポート **`8004`** (`0x1F44`) へバインドを試行し、他プロセス等で使用中の場合は OS 割り当てポート (`0`) にフォールバックする。
  - `SO_BROADCAST` および `SO_REUSEADDR`（macOS では加えて `SO_REUSEPORT`）を有効にする。
- **設定コマンド (Read / Write / Commit / Reset) の送信**:
  - ローカル `0.0.0.0:0` で `SO_BROADCAST` を有効化した UDP ソケットを使用する。
  - 対象デバイスが別サブネット（例: 工場出荷時 `2.x.x.x/8` と Mac 側の `192.168.x.x`）に存在しても通信できるよう、宛先は **`255.255.255.255:63879`** へブロードキャスト送信し、パケット内部の 12 バイト `DeviceIdentity` で対象機を識別する。
  - 応答を受信するまで 1000 ms 間隔でリトライ送信を行う（デフォルトタイムアウト 3000 ms）。
- **macOS における NIC 指定**:
  - macOS では `255.255.255.255` 宛てブロードキャストが既定ルート側の NIC（Wi-Fi 等）へ送出されやすいため、`getifaddrs` で取得した有効な IPv4 NIC ごとに `setsockopt(..., IPPROTO_IP, IP_BOUND_IF, &if_index, ...)` を設定し、必要に応じて各 NIC のディレクテッドブロードキャストアドレスも併用する。

---

## 2. チェックサム (CRC-16/MODBUS)

保護対象バイト列に対して標準 **CRC-16/MODBUS** を計算し、ワイヤ上には **ビッグエンディアン**（上位バイト先頭）で格納する。

- 多項式: `0xA001`（反転表現、通常表現 `0x8005`）
- 初期値: `0xFFFF`
- 入出力ビット反転: あり（RefIn = true, RefOut = true）
- 最終 XOR: `0x0000`
- バイト順: **`crc.to_be_bytes()`**（上位バイト、下位バイトの順）

### テストベクタ
- 入力（20 bytes）:
  `03 00 00 18 00 00 00 00 04 00 00 90 00 00 00 00 a4 d3 16 06`
- CRC-16/MODBUS 計算値: `0x4DEB`
- ワイヤ上の 2 バイト表現: **`4D EB`**

---

## 3. 共通フォーマット

### 3.1 共通ヘッダ（8 bytes）

| オフセット | サイズ | 型 | 説明 |
| :--- | :--- | :--- | :--- |
| `0x00` | 1 | `u8` | **Opcode**（応答パケットは `request_opcode \| 0x80`） |
| `0x01` | 1 | `u8` | **Status**（要求時および正常応答時は `0x00`） |
| `0x02` | 2 | `u16` BE | **Length**（パケット全体のバイト長） |
| `0x04` | 4 | `[u8; 4]` | **Reserved**（`00 00 00 00`） |

### 3.2 デバイス識別子 `DeviceIdentity`（12 bytes）

| オフセット | サイズ | 型 | 説明 |
| :--- | :--- | :--- | :--- |
| `0x00` | 4 | `u32` LE | **Device Type ID** |
| `0x04` | 2 | `[u8; 2]` | **Reserved**（探索応答で受け取った値をそのまま保持して送信する） |
| `0x06` | 6 | `[u8; 6]` | **MAC Address** |

#### 既知の Device Type ID
| ID (Little Endian 値) | 機種名 |
| :--- | :--- |
| `0x90000001` | `ArtNet-DMX1` |
| `0x90000002` | `ArtNet-DMX2` |
| `0x90000004` | `ArtNet-DMX4` |
| `0x90000008` | `ArtNet-DMX8` |
| `0x90000011` | `ArtNet-DMX-EM` |
| `0x90000021` | `ArtNet-RDM-EM` |
| `0x80005350` | `ARTNET-WIFI-MODULE` |
| `0x11510080` | `WF-10` |

### 3.3 24 バイトターゲット要求フォーマット

`0x16`, `0x03`, `0x04`, `0x7E`, `0x7F` の各要求で共通使用される 24 バイト (`0x18`) パケット。

| オフセット | サイズ | 内容 |
| :--- | :--- | :--- |
| `0x00..0x08` | 8 | 共通ヘッダ (`opcode`, `0x00`, `0x0018`, `0,0,0,0`) |
| `0x08..0x14` | 12 | 対象デバイスの `DeviceIdentity` |
| `0x14..0x16` | 2 | `crc16_modbus_be(packet[0x00..0x14])` |
| `0x16..0x18` | 2 | `00 00` |

---

## 4. コマンド詳細

### 4.1 探索: Broadcast Search (`0x01` → `0x81`)

- **要求（可変長: `8 + 12 * N` bytes、CRC なし）**:
  - `0x00..0x08`: 共通ヘッダ (`opcode = 0x01`, `length = 8 + 12 * N`)
  - `0x08..`: 探索済み `DeviceIdentity`（12 bytes × `N` 個）。ここに含まれるデバイスは再応答を抑制する。
- **応答（24 bytes = `0x18`）**:
  - `0x00`: `0x81`
  - `0x02..0x04`: `0x0018`
  - `0x08..0x14`: `DeviceIdentity` (12 bytes)
  - `0x14..0x18`: 現在の `IPv4` アドレス（4 bytes、例: `[2, 168, 0, 8]`）

### 4.2 基本情報取得: Read Basic Information (`0x16` → `0x96`)

- **要求**: 24 バイトターゲット要求 (`opcode = 0x16`)
- **応答（80 bytes = `0x50`）**:
  - `0x00`: `0x96`
  - `0x08..0x0C`: `serial_number` (`u32` BE)
  - `0x0C..0x1C`: `firmware_version`（16 bytes, NUL 終端 ASCII）
  - `0x1C..0x2C`: `hardware_version`（16 bytes, NUL 終端 ASCII）
  - `0x2C..0x3C`: `module_name`（16 bytes, NUL 終端 ASCII）
  - `0x3E..0x44`: `node_a_mac`（6 bytes）
  - `0x46..0x4C`: `node_b_mac`（6 bytes、DMX4 では未使用）

### 4.3 基本設定読込・書込: Basic Settings (`0x03` → `0x83` / `0x07` → `0x87`)

- **読込要求**: 24 バイトターゲット要求 (`opcode = 0x03`)
- **読込応答**: 96 bytes (`0x60`), `0x00 == 0x83`, `0x08..0x60` が下記 **88 バイト (`0x58`) `BasicSettings` ブロック**
- **書込要求**: 108 bytes (`0x6C`)
  - `0x00..0x08`: 共通ヘッダ (`opcode = 0x07`, `length = 0x006C`)
  - `0x08..0x14`: `DeviceIdentity` (12 bytes)
  - `0x14..0x6C`: 88 バイト `BasicSettings` ブロック（末尾 CRC 更新済み）
- **書込応答**: 8 bytes (`0x00 == 0x87`, `0x01 == 0x00` で成功)

#### `BasicSettings` ブロック（88 bytes = `0x58`）
| ブロック内オフセット | サイズ | 型 | 説明 |
| :--- | :--- | :--- | :--- |
| `0x00..0x20` | 32 | ASCII | `device_name`（NUL パディング） |
| `0x20` | 1 | `u8` | `dmx_hold_time`: `0=Forever`, `1=10m`, `2=5m`, `3=60s`, `4=30s`, `5=10s`, `6=Off` |
| `0x21` | 1 | `u8` | `display_hold_time`: `0=AlwaysOn`, `1=10s`, `2=30s`, `3=1m`, `4=2m` |
| `0x22` | 1 | `u8` | `rdm_enable`（`ArtNet-RDM-EM`: `0=Off`, `1=On`。他機種では読込時の値をそのまま保持） |
| `0x23` | 1 | `u8` | `ip_mode`: `0=2.x.x.x(Auto)`, `1=10.x.x.x(Auto)`, `2=DHCP`, `3=Custom IP` |
| `0x24..0x28` | 4 | `[u8; 4]` | `active_ip`（現在の実効 IP、書込時は元の値を保持） |
| `0x28..0x2C` | 4 | `[u8; 4]` | `active_subnet_mask`（書込時は元の値を保持） |
| `0x2C..0x30` | 4 | `[u8; 4]` | `active_gateway`（書込時は元の値を保持） |
| `0x30..0x34` | 4 | `[u8; 4]` | `custom_ip`（Custom IP モード時の設定値） |
| `0x34..0x38` | 4 | `[u8; 4]` | `custom_subnet_mask` |
| `0x38..0x3C` | 4 | `[u8; 4]` | `custom_gateway` |
| `0x3C..0x48` | 12 | `[u8; 12]` | `node_b_active_net`（`ArtNet-DMX8` の NodeB 実効 IP / Subnet / Gateway 各 4 bytes。他機種は元の値を保持） |
| `0x48..0x54` | 12 | `[u8; 12]` | `node_b_custom_net`（`ArtNet-DMX8` の NodeB Custom IP / Subnet / Gateway 各 4 bytes。他機種は元の値を保持） |
| `0x54..0x56` | 2 | `[u8; 2]` | `crc16_modbus_be(block[0x00..0x54])` |
| `0x56..0x58` | 2 | `[u8; 2]` | 末尾パディング（元の値を保持） |

### 4.4 ポート設定読込・書込: NodeA / NodeB Settings (`0x04` → `0x84`, `0x08` → `0x88` / `0x05` → `0x85`, `0x09` → `0x89`)

- **NodeA（DMX 1–4）**:
  - 読込要求: `opcode = 0x04`（24 バイト）→ 応答: `opcode = 0x84`（60 bytes = `0x3C`）
  - 書込要求: `opcode = 0x08`（72 bytes = `0x48`）→ 応答: `opcode = 0x88`（8 bytes, `status == 0x00`）
- **NodeB（DMX 5–8、`ArtNet-DMX8` のみ）**:
  - 読込要求: `opcode = 0x05`（24 バイト）→ 応答: `opcode = 0x85`（60 bytes = `0x3C`）
  - 書込要求: `opcode = 0x09`（72 bytes = `0x48`）→ 応答: `opcode = 0x89`（8 bytes, `status == 0x00`）
- いずれも応答 `0x08..0x3C`（書込要求 `0x14..0x48`）が下記 **52 バイト (`0x34`) ポート設定ブロック**。

#### `NodeASettings` ブロック（52 bytes = `0x34`）
4 ポート × 12 バイト (`0x00..0x30`) + CRC (`0x30..0x32`) + 末尾 2 バイト (`0x32..0x34`)。

各ポート（`i = 0..4`, 先頭 `base = i * 12`）のレイアウト:
| ポート内オフセット | サイズ | 型 | 説明 |
| :--- | :--- | :--- | :--- |
| `+0x00` | 1 | `u8` | `mode`: `0=Input`, `1=Output` |
| `+0x01` | 1 | `u8` | `reserved_1`（元の値を保持） |
| `+0x02` | 1 | `u8` | `universe`: `0..=255`（Art-Net SubNet/Universe 表示は `(u >> 4)-(u & 0x0F)`） |
| `+0x03` | 1 | `u8` | `frame_rate`: `10..=40` (Hz) |
| `+0x04` | 1 | `u8` | `merge`: `0=OFF`, `1=HTP`, `2=LTP`, `3=Backup` |
| `+0x05..0x07` | 2 | `[u8; 2]` | `reserved_5_6`（元の値を保持） |
| `+0x07` | 1 | `u8` | `unicast_enabled`: `0=Disabled`, `1=Enabled` |
| `+0x08..0x0C` | 4 | `[u8; 4]` | `unicast_ip` |

- `block[0x30..0x32]`: `crc16_modbus_be(block[0x00..0x30])`
- `block[0x32..0x34]`: 2 バイト末尾領域（元の値を保持）

### 4.5 設定反映・再起動: Commit / Reboot (`0x7E` → `0xFE`)

設定書込 (`0x07` / `0x08`) の後に送信し、不揮発保存および設定反映を行う。
- **要求**: 24 バイトターゲット要求 (`opcode = 0x7E`)
- **応答**: 8 bytes (`0x00 == 0xFE`, `0x01 == 0x00` で成功)

### 4.6 工場出荷時リセット: Factory Reset (`0x7F` → `0xFF`)

- **要求**: 24 バイトターゲット要求 (`opcode = 0x7F`)
- **応答**: 8 bytes (`0x00 == 0xFF`, `0x01 == 0x00` で成功)
