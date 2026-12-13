//! Wire protocol data structures, encoders, and decoders.

use std::fmt;
use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::crc::crc16_modbus_be;

/// UDP destination port used by the configuration protocol.
pub const CONFIG_DEST_PORT: u16 = 63879;

/// Preferred local UDP source port for broadcast discovery.
pub const DISCOVERY_LOCAL_PORT: u16 = 8004;

/// Common 8-byte header size.
pub const HEADER_LEN: usize = 8;

/// Target device identity size.
pub const IDENTITY_LEN: usize = 12;

/// Target request packet length (opcodes 0x16, 0x03, 0x04, 0x7E, 0x7F).
pub const TARGET_REQ_LEN: usize = 24;

/// Basic Settings payload length.
pub const BASIC_SETTINGS_LEN: usize = 88;

/// NodeA 4-port settings payload length.
pub const NODE_A_SETTINGS_LEN: usize = 52;

/// Protocol opcodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Opcode {
    BroadcastSearch = 0x01,
    ReadBasicSettings = 0x03,
    ReadNodeASettings = 0x04,
    ReadNodeBSettings = 0x05,
    WriteBasicSettings = 0x07,
    WriteNodeASettings = 0x08,
    WriteNodeBSettings = 0x09,
    ReadBasicInfo = 0x16,
    CommitReboot = 0x7E,
    FactoryReset = 0x7F,
}

impl Opcode {
    /// Returns the expected response opcode (`opcode | 0x80`).
    pub const fn response_opcode(self) -> u8 {
        (self as u8) | 0x80
    }
}

/// Errors produced while encoding or decoding protocol packets.
#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("packet too short: expected at least {expected} bytes, got {actual}")]
    PacketTooShort { expected: usize, actual: usize },

    #[error("unexpected opcode: expected 0x{expected:02X}, got 0x{actual:02X}")]
    UnexpectedOpcode { expected: u8, actual: u8 },

    #[error("device returned non-zero status code 0x{0:02X}")]
    DeviceErrorStatus(u8),

    #[error("invalid packet length field: expected {expected}, got {actual}")]
    InvalidLengthField { expected: u16, actual: u16 },

    #[error("invalid enum value {value} for {field}")]
    InvalidEnumValue { field: &'static str, value: u8 },

    #[error("frame rate {0} Hz is outside allowed range 10..=40")]
    InvalidFrameRate(u8),
}

/// Known ArtNet-DMX hardware model identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeviceType {
    ArtNetDmx1,
    ArtNetDmx2,
    ArtNetDmx4,
    ArtNetDmx8,
    ArtNetDmxEm,
    ArtNetRdmEm,
    ArtNetWifiModule,
    Wf10,
    Unknown(u32),
}

impl DeviceType {
    pub fn from_raw(raw: u32) -> Self {
        match raw {
            0x9000_0001 => Self::ArtNetDmx1,
            0x9000_0002 => Self::ArtNetDmx2,
            0x9000_0004 => Self::ArtNetDmx4,
            0x9000_0008 => Self::ArtNetDmx8,
            0x9000_0011 => Self::ArtNetDmxEm,
            0x9000_0021 => Self::ArtNetRdmEm,
            0x8000_5350 => Self::ArtNetWifiModule,
            0x1151_0080 => Self::Wf10,
            other => Self::Unknown(other),
        }
    }

    pub fn to_raw(self) -> u32 {
        match self {
            Self::ArtNetDmx1 => 0x9000_0001,
            Self::ArtNetDmx2 => 0x9000_0002,
            Self::ArtNetDmx4 => 0x9000_0004,
            Self::ArtNetDmx8 => 0x9000_0008,
            Self::ArtNetDmxEm => 0x9000_0011,
            Self::ArtNetRdmEm => 0x9000_0021,
            Self::ArtNetWifiModule => 0x8000_5350,
            Self::Wf10 => 0x1151_0080,
            Self::Unknown(raw) => raw,
        }
    }

    pub fn display_name(self) -> String {
        match self {
            Self::ArtNetDmx1 => "ArtNet-DMX1".to_string(),
            Self::ArtNetDmx2 => "ArtNet-DMX2".to_string(),
            Self::ArtNetDmx4 => "ArtNet-DMX4".to_string(),
            Self::ArtNetDmx8 => "ArtNet-DMX8".to_string(),
            Self::ArtNetDmxEm => "ArtNet-DMX-EM".to_string(),
            Self::ArtNetRdmEm => "ArtNet-RDM-EM".to_string(),
            Self::ArtNetWifiModule => "ARTNET-WIFI-MODULE".to_string(),
            Self::Wf10 => "WF-10".to_string(),
            Self::Unknown(raw) => format!("Unknown(0x{raw:08X})"),
        }
    }

    /// Number of DMX ports belonging to NodeA for this device model.
    pub const fn node_a_port_count(self) -> usize {
        match self {
            Self::ArtNetDmx1 | Self::ArtNetDmxEm | Self::ArtNetRdmEm => 1,
            Self::ArtNetDmx2 => 2,
            Self::ArtNetDmx4 | Self::ArtNetDmx8 => 4,
            Self::ArtNetWifiModule | Self::Wf10 | Self::Unknown(_) => 4,
        }
    }

    /// Whether this model exposes a secondary NodeB interface (DMX ports 5..=8).
    pub const fn has_node_b(self) -> bool {
        matches!(self, Self::ArtNetDmx8)
    }

    /// Whether this model supports the RDM Enable toggle stored at BasicSettings[0x22].
    pub const fn has_rdm(self) -> bool {
        matches!(self, Self::ArtNetRdmEm)
    }
}

impl fmt::Display for DeviceType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display_name())
    }
}

/// 12-byte device identity sent in discovery responses and used to target a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceIdentity {
    pub device_type: DeviceType,
    pub reserved: [u8; 2],
    pub mac: [u8; 6],
}

impl DeviceIdentity {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() < IDENTITY_LEN {
            return Err(ProtocolError::PacketTooShort {
                expected: IDENTITY_LEN,
                actual: bytes.len(),
            });
        }
        let raw_type = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let reserved = [bytes[4], bytes[5]];
        let mut mac = [0u8; 6];
        mac.copy_from_slice(&bytes[6..12]);
        Ok(Self {
            device_type: DeviceType::from_raw(raw_type),
            reserved,
            mac,
        })
    }

    pub fn to_bytes(&self) -> [u8; IDENTITY_LEN] {
        let mut out = [0u8; IDENTITY_LEN];
        out[0..4].copy_from_slice(&self.device_type.to_raw().to_le_bytes());
        out[4..6].copy_from_slice(&self.reserved);
        out[6..12].copy_from_slice(&self.mac);
        out
    }

    pub fn mac_colon_string(&self) -> String {
        format!(
            "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
            self.mac[0], self.mac[1], self.mac[2], self.mac[3], self.mac[4], self.mac[5]
        )
    }

    pub fn mac_dash_string(&self) -> String {
        format!(
            "{:02X}-{:02X}-{:02X}-{:02X}-{:02X}-{:02X}",
            self.mac[0], self.mac[1], self.mac[2], self.mac[3], self.mac[4], self.mac[5]
        )
    }
}

/// Device entry returned from Broadcast Search (`0x81`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredDevice {
    pub identity: DeviceIdentity,
    pub ip: Ipv4Addr,
    pub interface_name: Option<String>,
}

/// Device hardware/firmware information returned by `0x96`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasicInfo {
    pub serial_number: u32,
    pub firmware_version: String,
    pub hardware_version: String,
    pub module_name: String,
    pub node_a_mac: [u8; 6],
    pub node_b_mac: [u8; 6],
}

/// DMX output hold behavior when Ethernet signal is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DmxHoldTime {
    Forever = 0,
    Minutes10 = 1,
    Minutes5 = 2,
    Seconds60 = 3,
    Seconds30 = 4,
    Seconds10 = 5,
    Off = 6,
}

impl DmxHoldTime {
    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0 => Ok(Self::Forever),
            1 => Ok(Self::Minutes10),
            2 => Ok(Self::Minutes5),
            3 => Ok(Self::Seconds60),
            4 => Ok(Self::Seconds30),
            5 => Ok(Self::Seconds10),
            6 => Ok(Self::Off),
            _ => Err(ProtocolError::InvalidEnumValue {
                field: "dmx_hold_time",
                value: v,
            }),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Forever => "Forever",
            Self::Minutes10 => "10 minutes",
            Self::Minutes5 => "5 minutes",
            Self::Seconds60 => "60 seconds",
            Self::Seconds30 => "30 seconds",
            Self::Seconds10 => "10 seconds",
            Self::Off => "Off",
        }
    }
}

/// Front-panel display backlight timeout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DisplayHoldTime {
    AlwaysOn = 0,
    Seconds10 = 1,
    Seconds30 = 2,
    Minutes1 = 3,
    Minutes2 = 4,
}

impl DisplayHoldTime {
    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0 => Ok(Self::AlwaysOn),
            1 => Ok(Self::Seconds10),
            2 => Ok(Self::Seconds30),
            3 => Ok(Self::Minutes1),
            4 => Ok(Self::Minutes2),
            _ => Err(ProtocolError::InvalidEnumValue {
                field: "display_hold_time",
                value: v,
            }),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AlwaysOn => "Always On",
            Self::Seconds10 => "10 seconds",
            Self::Seconds30 => "30 seconds",
            Self::Minutes1 => "1 minute",
            Self::Minutes2 => "2 minutes",
        }
    }
}

/// IP addressing mode for the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum IpMode {
    Auto2x = 0,
    Auto10x = 1,
    Dhcp = 2,
    Custom = 3,
}

impl IpMode {
    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0 => Ok(Self::Auto2x),
            1 => Ok(Self::Auto10x),
            2 => Ok(Self::Dhcp),
            3 => Ok(Self::Custom),
            _ => Err(ProtocolError::InvalidEnumValue {
                field: "ip_mode",
                value: v,
            }),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto2x => "2.x.x.x (Auto)",
            Self::Auto10x => "10.x.x.x (Auto)",
            Self::Dhcp => "DHCP",
            Self::Custom => "Custom IP",
        }
    }
}

/// 88-byte Basic Settings configuration block (`0x83` / `0x07`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasicSettings {
    pub device_name: String,
    pub dmx_hold_time: DmxHoldTime,
    pub display_hold_time: DisplayHoldTime,
    pub reserved_22: u8,
    pub ip_mode: IpMode,
    pub active_ip: Ipv4Addr,
    pub active_subnet_mask: Ipv4Addr,
    pub active_gateway: Ipv4Addr,
    pub custom_ip: Ipv4Addr,
    pub custom_subnet_mask: Ipv4Addr,
    pub custom_gateway: Ipv4Addr,
    pub node_b_active_net: [u8; 12],
    pub node_b_custom_net: [u8; 12],
    pub trailing_padding: [u8; 2],
}

impl BasicSettings {
    pub fn from_payload(payload: &[u8]) -> Result<Self, ProtocolError> {
        if payload.len() < BASIC_SETTINGS_LEN {
            return Err(ProtocolError::PacketTooShort {
                expected: BASIC_SETTINGS_LEN,
                actual: payload.len(),
            });
        }
        let mut node_b_active_net = [0u8; 12];
        node_b_active_net.copy_from_slice(&payload[0x3C..0x48]);
        let mut node_b_custom_net = [0u8; 12];
        node_b_custom_net.copy_from_slice(&payload[0x48..0x54]);

        Ok(Self {
            device_name: parse_nul_ascii(&payload[0x00..0x20]),
            dmx_hold_time: DmxHoldTime::from_u8(payload[0x20])?,
            display_hold_time: DisplayHoldTime::from_u8(payload[0x21])?,
            reserved_22: payload[0x22],
            ip_mode: IpMode::from_u8(payload[0x23])?,
            active_ip: read_ipv4(&payload[0x24..0x28]),
            active_subnet_mask: read_ipv4(&payload[0x28..0x2C]),
            active_gateway: read_ipv4(&payload[0x2C..0x30]),
            custom_ip: read_ipv4(&payload[0x30..0x34]),
            custom_subnet_mask: read_ipv4(&payload[0x34..0x38]),
            custom_gateway: read_ipv4(&payload[0x38..0x3C]),
            node_b_active_net,
            node_b_custom_net,
            trailing_padding: [payload[0x56], payload[0x57]],
        })
    }

    pub fn to_payload(&self) -> [u8; BASIC_SETTINGS_LEN] {
        let mut buf = [0u8; BASIC_SETTINGS_LEN];
        write_nul_ascii(&self.device_name, &mut buf[0x00..0x20]);
        buf[0x20] = self.dmx_hold_time as u8;
        buf[0x21] = self.display_hold_time as u8;
        buf[0x22] = self.reserved_22;
        buf[0x23] = self.ip_mode as u8;
        buf[0x24..0x28].copy_from_slice(&self.active_ip.octets());
        buf[0x28..0x2C].copy_from_slice(&self.active_subnet_mask.octets());
        buf[0x2C..0x30].copy_from_slice(&self.active_gateway.octets());
        buf[0x30..0x34].copy_from_slice(&self.custom_ip.octets());
        buf[0x34..0x38].copy_from_slice(&self.custom_subnet_mask.octets());
        buf[0x38..0x3C].copy_from_slice(&self.custom_gateway.octets());
        buf[0x3C..0x48].copy_from_slice(&self.node_b_active_net);
        buf[0x48..0x54].copy_from_slice(&self.node_b_custom_net);
        let crc = crc16_modbus_be(&buf[0x00..0x54]);
        buf[0x54..0x56].copy_from_slice(&crc);
        buf[0x56..0x58].copy_from_slice(&self.trailing_padding);
        buf
    }

    /// Extracts `(ip, subnet_mask, gateway)` from `node_b_active_net`.
    pub fn node_b_active_network(&self) -> (Ipv4Addr, Ipv4Addr, Ipv4Addr) {
        (
            read_ipv4(&self.node_b_active_net[0..4]),
            read_ipv4(&self.node_b_active_net[4..8]),
            read_ipv4(&self.node_b_active_net[8..12]),
        )
    }

    /// Extracts `(ip, subnet_mask, gateway)` from `node_b_custom_net`.
    pub fn node_b_custom_network(&self) -> (Ipv4Addr, Ipv4Addr, Ipv4Addr) {
        (
            read_ipv4(&self.node_b_custom_net[0..4]),
            read_ipv4(&self.node_b_custom_net[4..8]),
            read_ipv4(&self.node_b_custom_net[8..12]),
        )
    }

    /// Updates `node_b_custom_net` with `(ip, subnet_mask, gateway)`.
    pub fn set_node_b_custom_network(
        &mut self,
        ip: Ipv4Addr,
        subnet_mask: Ipv4Addr,
        gateway: Ipv4Addr,
    ) {
        self.node_b_custom_net[0..4].copy_from_slice(&ip.octets());
        self.node_b_custom_net[4..8].copy_from_slice(&subnet_mask.octets());
        self.node_b_custom_net[8..12].copy_from_slice(&gateway.octets());
    }
}

/// Direction of a DMX port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PortMode {
    Input = 0,
    Output = 1,
}

impl PortMode {
    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0 => Ok(Self::Input),
            1 => Ok(Self::Output),
            _ => Err(ProtocolError::InvalidEnumValue {
                field: "port_mode",
                value: v,
            }),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Input => "Input",
            Self::Output => "Output",
        }
    }
}

/// DMX merge policy for a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum MergeMode {
    Off = 0,
    Htp = 1,
    Ltp = 2,
    Backup = 3,
}

impl MergeMode {
    pub fn from_u8(v: u8) -> Result<Self, ProtocolError> {
        match v {
            0 => Ok(Self::Off),
            1 => Ok(Self::Htp),
            2 => Ok(Self::Ltp),
            3 => Ok(Self::Backup),
            _ => Err(ProtocolError::InvalidEnumValue {
                field: "merge_mode",
                value: v,
            }),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Htp => "HTP",
            Self::Ltp => "LTP",
            Self::Backup => "Backup",
        }
    }
}

/// Configuration for a single DMX port (12 bytes on the wire).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmxPortConfig {
    pub mode: PortMode,
    pub reserved_1: u8,
    pub universe: u8,
    pub frame_rate: u8,
    pub merge: MergeMode,
    pub reserved_5_6: [u8; 2],
    pub unicast_enabled: bool,
    pub unicast_ip: Ipv4Addr,
}

impl DmxPortConfig {
    /// Returns `(subnet, universe)` nibbles matching Art-Net `(U >> 4)-(U & 0x0F)`.
    pub fn artnet_subnet_universe(&self) -> (u8, u8) {
        (self.universe >> 4, self.universe & 0x0F)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() < 12 {
            return Err(ProtocolError::PacketTooShort {
                expected: 12,
                actual: bytes.len(),
            });
        }
        Ok(Self {
            mode: PortMode::from_u8(bytes[0])?,
            reserved_1: bytes[1],
            universe: bytes[2],
            frame_rate: bytes[3],
            merge: MergeMode::from_u8(bytes[4])?,
            reserved_5_6: [bytes[5], bytes[6]],
            unicast_enabled: bytes[7] != 0,
            unicast_ip: read_ipv4(&bytes[8..12]),
        })
    }

    pub fn to_bytes(&self) -> Result<[u8; 12], ProtocolError> {
        if !(10..=40).contains(&self.frame_rate) {
            return Err(ProtocolError::InvalidFrameRate(self.frame_rate));
        }
        let mut out = [0u8; 12];
        out[0] = self.mode as u8;
        out[1] = self.reserved_1;
        out[2] = self.universe;
        out[3] = self.frame_rate;
        out[4] = self.merge as u8;
        out[5..7].copy_from_slice(&self.reserved_5_6);
        out[7] = u8::from(self.unicast_enabled);
        out[8..12].copy_from_slice(&self.unicast_ip.octets());
        Ok(out)
    }
}

/// 52-byte NodeA 4-port settings payload (`0x84` / `0x08`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeASettings {
    pub ports: [DmxPortConfig; 4],
    pub trailing: [u8; 2],
}

impl NodeASettings {
    pub fn from_payload(payload: &[u8]) -> Result<Self, ProtocolError> {
        if payload.len() < NODE_A_SETTINGS_LEN {
            return Err(ProtocolError::PacketTooShort {
                expected: NODE_A_SETTINGS_LEN,
                actual: payload.len(),
            });
        }
        let ports = [
            DmxPortConfig::from_bytes(&payload[0..12])?,
            DmxPortConfig::from_bytes(&payload[12..24])?,
            DmxPortConfig::from_bytes(&payload[24..36])?,
            DmxPortConfig::from_bytes(&payload[36..48])?,
        ];
        Ok(Self {
            ports,
            trailing: [payload[0x32], payload[0x33]],
        })
    }

    pub fn to_payload(&self) -> Result<[u8; NODE_A_SETTINGS_LEN], ProtocolError> {
        let mut buf = [0u8; NODE_A_SETTINGS_LEN];
        for (i, port) in self.ports.iter().enumerate() {
            let chunk = port.to_bytes()?;
            buf[i * 12..(i + 1) * 12].copy_from_slice(&chunk);
        }
        let crc = crc16_modbus_be(&buf[0x00..0x30]);
        buf[0x30..0x32].copy_from_slice(&crc);
        buf[0x32..0x34].copy_from_slice(&self.trailing);
        Ok(buf)
    }
}

/// Builds a Broadcast Search (`0x01`) request containing already-known device identities.
pub fn encode_broadcast_search(known_devices: &[DeviceIdentity]) -> Vec<u8> {
    let total_len = HEADER_LEN + known_devices.len() * IDENTITY_LEN;
    let mut pkt = Vec::with_capacity(total_len);
    pkt.push(Opcode::BroadcastSearch as u8);
    pkt.push(0x00);
    pkt.extend_from_slice(&(total_len as u16).to_be_bytes());
    pkt.extend_from_slice(&[0u8; 4]);
    for dev in known_devices {
        pkt.extend_from_slice(&dev.to_bytes());
    }
    pkt
}

/// Decodes a 24-byte Broadcast Search response (`0x81`).
pub fn decode_broadcast_search_response(
    pkt: &[u8],
    interface_name: Option<String>,
) -> Result<DiscoveredDevice, ProtocolError> {
    check_header(pkt, Opcode::BroadcastSearch.response_opcode(), 24, false)?;
    let identity = DeviceIdentity::from_bytes(&pkt[8..20])?;
    let ip = read_ipv4(&pkt[20..24]);
    Ok(DiscoveredDevice {
        identity,
        ip,
        interface_name,
    })
}

/// Builds a 24-byte target request (`0x16`, `0x03`, `0x04`, `0x7E`, `0x7F`).
pub fn encode_target_request(opcode: Opcode, identity: &DeviceIdentity) -> [u8; TARGET_REQ_LEN] {
    let mut pkt = [0u8; TARGET_REQ_LEN];
    pkt[0] = opcode as u8;
    pkt[1] = 0x00;
    pkt[2..4].copy_from_slice(&(TARGET_REQ_LEN as u16).to_be_bytes());
    pkt[8..20].copy_from_slice(&identity.to_bytes());
    let crc = crc16_modbus_be(&pkt[0..20]);
    pkt[20..22].copy_from_slice(&crc);
    pkt
}

/// Decodes an 80-byte Read Basic Information response (`0x96`).
pub fn decode_basic_info_response(pkt: &[u8]) -> Result<BasicInfo, ProtocolError> {
    check_header(pkt, Opcode::ReadBasicInfo.response_opcode(), 80, false)?;
    let serial_number = u32::from_be_bytes([pkt[0x08], pkt[0x09], pkt[0x0A], pkt[0x0B]]);
    let firmware_version = parse_nul_ascii(&pkt[0x0C..0x1C]);
    let hardware_version = parse_nul_ascii(&pkt[0x1C..0x2C]);
    let module_name = parse_nul_ascii(&pkt[0x2C..0x3C]);
    let mut node_a_mac = [0u8; 6];
    node_a_mac.copy_from_slice(&pkt[0x3E..0x44]);
    let mut node_b_mac = [0u8; 6];
    node_b_mac.copy_from_slice(&pkt[0x46..0x4C]);
    Ok(BasicInfo {
        serial_number,
        firmware_version,
        hardware_version,
        module_name,
        node_a_mac,
        node_b_mac,
    })
}

/// Decodes a 96-byte Read Basic Settings response (`0x83`).
pub fn decode_basic_settings_response(pkt: &[u8]) -> Result<BasicSettings, ProtocolError> {
    check_header(pkt, Opcode::ReadBasicSettings.response_opcode(), 96, false)?;
    BasicSettings::from_payload(&pkt[8..96])
}

/// Encodes a 108-byte Write Basic Settings request (`0x07`).
pub fn encode_write_basic_settings(
    identity: &DeviceIdentity,
    settings: &BasicSettings,
) -> [u8; 108] {
    let mut pkt = [0u8; 108];
    pkt[0] = Opcode::WriteBasicSettings as u8;
    pkt[1] = 0x00;
    pkt[2..4].copy_from_slice(&(108u16).to_be_bytes());
    pkt[8..20].copy_from_slice(&identity.to_bytes());
    pkt[20..108].copy_from_slice(&settings.to_payload());
    pkt
}

/// Decodes a 60-byte Read NodeA Settings response (`0x84`).
pub fn decode_node_a_settings_response(pkt: &[u8]) -> Result<NodeASettings, ProtocolError> {
    decode_port_settings_response(pkt, Opcode::ReadNodeASettings)
}

/// Decodes a 60-byte Read NodeB Settings response (`0x85`).
pub fn decode_node_b_settings_response(pkt: &[u8]) -> Result<NodeASettings, ProtocolError> {
    decode_port_settings_response(pkt, Opcode::ReadNodeBSettings)
}

fn decode_port_settings_response(
    pkt: &[u8],
    expected_req: Opcode,
) -> Result<NodeASettings, ProtocolError> {
    check_header(pkt, expected_req.response_opcode(), 60, false)?;
    NodeASettings::from_payload(&pkt[8..60])
}

/// Encodes a 72-byte Write NodeA Settings request (`0x08`).
pub fn encode_write_node_a_settings(
    identity: &DeviceIdentity,
    settings: &NodeASettings,
) -> Result<[u8; 72], ProtocolError> {
    encode_write_port_settings(Opcode::WriteNodeASettings, identity, settings)
}

/// Encodes a 72-byte Write NodeB Settings request (`0x09`).
pub fn encode_write_node_b_settings(
    identity: &DeviceIdentity,
    settings: &NodeASettings,
) -> Result<[u8; 72], ProtocolError> {
    encode_write_port_settings(Opcode::WriteNodeBSettings, identity, settings)
}

fn encode_write_port_settings(
    opcode: Opcode,
    identity: &DeviceIdentity,
    settings: &NodeASettings,
) -> Result<[u8; 72], ProtocolError> {
    let mut pkt = [0u8; 72];
    pkt[0] = opcode as u8;
    pkt[1] = 0x00;
    pkt[2..4].copy_from_slice(&(72u16).to_be_bytes());
    pkt[8..20].copy_from_slice(&identity.to_bytes());
    pkt[20..72].copy_from_slice(&settings.to_payload()?);
    Ok(pkt)
}

/// Validates an 8-byte ACK response (`0x87`, `0x88`, `0xFE`, `0xFF`).
pub fn decode_ack_response(pkt: &[u8], expected_req: Opcode) -> Result<(), ProtocolError> {
    check_header(pkt, expected_req.response_opcode(), 8, true)
}

fn check_header(
    pkt: &[u8],
    expected_opcode: u8,
    expected_min_len: usize,
    require_zero_status: bool,
) -> Result<(), ProtocolError> {
    if pkt.len() < expected_min_len {
        return Err(ProtocolError::PacketTooShort {
            expected: expected_min_len,
            actual: pkt.len(),
        });
    }
    if pkt[0] != expected_opcode {
        return Err(ProtocolError::UnexpectedOpcode {
            expected: expected_opcode,
            actual: pkt[0],
        });
    }
    if require_zero_status && pkt[1] != 0 {
        return Err(ProtocolError::DeviceErrorStatus(pkt[1]));
    }
    Ok(())
}

fn read_ipv4(bytes: &[u8]) -> Ipv4Addr {
    Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3])
}

fn parse_nul_ascii(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

fn write_nul_ascii(text: &str, dst: &mut [u8]) {
    dst.fill(0);
    let raw = text.as_bytes();
    let n = raw.len().min(dst.len().saturating_sub(1));
    dst[..n].copy_from_slice(&raw[..n]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_identity() -> DeviceIdentity {
        DeviceIdentity {
            device_type: DeviceType::ArtNetDmx4,
            reserved: [0x00, 0x00],
            mac: [0x00, 0x00, 0xA4, 0xD3, 0x16, 0x06],
        }
    }

    #[test]
    fn target_request_matches_crc_vector() {
        let id = sample_identity();
        let pkt = encode_target_request(Opcode::ReadBasicSettings, &id);
        assert_eq!(pkt.len(), 24);
        assert_eq!(
            &pkt[..20],
            &[
                0x03, 0x00, 0x00, 0x18, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x90, 0x00, 0x00,
                0x00, 0x00, 0xA4, 0xD3, 0x16, 0x06
            ]
        );
        assert_eq!(&pkt[20..22], &[0x4D, 0xEB]);
        assert_eq!(&pkt[22..24], &[0x00, 0x00]);
    }

    #[test]
    fn broadcast_search_roundtrip() {
        let id = sample_identity();
        let req = encode_broadcast_search(&[id]);
        assert_eq!(req.len(), 20);
        assert_eq!(req[0], 0x01);
        assert_eq!(u16::from_be_bytes([req[2], req[3]]), 20);

        let mut resp = [0u8; 24];
        resp[0] = 0x81;
        resp[2..4].copy_from_slice(&24u16.to_be_bytes());
        resp[8..20].copy_from_slice(&id.to_bytes());
        resp[20..24].copy_from_slice(&[2, 168, 0, 8]);

        let dev = decode_broadcast_search_response(&resp, Some("en0".into())).unwrap();
        assert_eq!(dev.identity, id);
        assert_eq!(dev.ip, Ipv4Addr::new(2, 168, 0, 8));
        assert_eq!(dev.interface_name.as_deref(), Some("en0"));
    }

    #[test]
    fn basic_settings_preserves_reserved_and_active_fields() {
        let settings = BasicSettings {
            device_name: "ARTNET-4X".to_string(),
            dmx_hold_time: DmxHoldTime::Forever,
            display_hold_time: DisplayHoldTime::Minutes2,
            reserved_22: 0x5A,
            ip_mode: IpMode::Custom,
            active_ip: Ipv4Addr::new(2, 168, 0, 8),
            active_subnet_mask: Ipv4Addr::new(255, 0, 0, 0),
            active_gateway: Ipv4Addr::new(0, 0, 0, 0),
            custom_ip: Ipv4Addr::new(192, 168, 1, 50),
            custom_subnet_mask: Ipv4Addr::new(255, 255, 255, 0),
            custom_gateway: Ipv4Addr::new(192, 168, 1, 1),
            node_b_active_net: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
            node_b_custom_net: [12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1],
            trailing_padding: [0xAB, 0xCD],
        };
        let write_pkt = encode_write_basic_settings(&sample_identity(), &settings);
        assert_eq!(write_pkt.len(), 108);
        assert_eq!(write_pkt[0], 0x07);
        assert_eq!(u16::from_be_bytes([write_pkt[2], write_pkt[3]]), 108);

        let payload = &write_pkt[20..108];
        assert_eq!(&payload[0x54..0x56], &crc16_modbus_be(&payload[0x00..0x54]));
        let decoded = BasicSettings::from_payload(payload).unwrap();
        assert_eq!(decoded, settings);
    }

    #[test]
    fn node_a_settings_roundtrip_and_frame_rate_validation() {
        let mut settings = NodeASettings {
            ports: [
                DmxPortConfig {
                    mode: PortMode::Output,
                    reserved_1: 0x11,
                    universe: 0,
                    frame_rate: 35,
                    merge: MergeMode::Off,
                    reserved_5_6: [0x22, 0x33],
                    unicast_enabled: false,
                    unicast_ip: Ipv4Addr::new(2, 255, 255, 255),
                },
                DmxPortConfig {
                    mode: PortMode::Input,
                    reserved_1: 0,
                    universe: 0x12,
                    frame_rate: 40,
                    merge: MergeMode::Htp,
                    reserved_5_6: [0, 0],
                    unicast_enabled: true,
                    unicast_ip: Ipv4Addr::new(2, 0, 0, 10),
                },
                DmxPortConfig {
                    mode: PortMode::Output,
                    reserved_1: 0,
                    universe: 2,
                    frame_rate: 30,
                    merge: MergeMode::Ltp,
                    reserved_5_6: [0, 0],
                    unicast_enabled: false,
                    unicast_ip: Ipv4Addr::new(2, 255, 255, 255),
                },
                DmxPortConfig {
                    mode: PortMode::Output,
                    reserved_1: 0,
                    universe: 3,
                    frame_rate: 10,
                    merge: MergeMode::Backup,
                    reserved_5_6: [0, 0],
                    unicast_enabled: false,
                    unicast_ip: Ipv4Addr::new(2, 255, 255, 255),
                },
            ],
            trailing: [0xEE, 0xFF],
        };

        let pkt = encode_write_node_a_settings(&sample_identity(), &settings).unwrap();
        assert_eq!(pkt.len(), 72);
        assert_eq!(pkt[0], 0x08);
        let payload = &pkt[20..72];
        assert_eq!(&payload[0x30..0x32], &crc16_modbus_be(&payload[0x00..0x30]));
        let decoded = NodeASettings::from_payload(payload).unwrap();
        assert_eq!(decoded, settings);
        assert_eq!(decoded.ports[1].artnet_subnet_universe(), (1, 2));

        settings.ports[0].frame_rate = 5;
        assert!(matches!(
            encode_write_node_a_settings(&sample_identity(), &settings),
            Err(ProtocolError::InvalidFrameRate(5))
        ));
    }

    #[test]
    fn ack_response_checks_opcode_and_status() {
        assert!(decode_ack_response(&[0xFE, 0x00, 0, 8, 0, 0, 0, 0], Opcode::CommitReboot).is_ok());
        assert!(matches!(
            decode_ack_response(&[0xFE, 0x01, 0, 8, 0, 0, 0, 0], Opcode::CommitReboot),
            Err(ProtocolError::DeviceErrorStatus(1))
        ));
    }

    #[test]
    fn node_b_and_device_capabilities_work() {
        assert_eq!(DeviceType::ArtNetDmx1.node_a_port_count(), 1);
        assert_eq!(DeviceType::ArtNetDmx2.node_a_port_count(), 2);
        assert_eq!(DeviceType::ArtNetDmx4.node_a_port_count(), 4);
        assert!(DeviceType::ArtNetDmx8.has_node_b());
        assert!(!DeviceType::ArtNetDmx4.has_node_b());
        assert!(DeviceType::ArtNetRdmEm.has_rdm());
        assert!(!DeviceType::ArtNetDmx4.has_rdm());

        let settings = NodeASettings {
            ports: std::array::from_fn(|i| DmxPortConfig {
                mode: PortMode::Output,
                reserved_1: 0,
                universe: (i + 4) as u8,
                frame_rate: 35,
                merge: MergeMode::Off,
                reserved_5_6: [0, 0],
                unicast_enabled: false,
                unicast_ip: Ipv4Addr::new(2, 255, 255, 255),
            }),
            trailing: [0, 0],
        };
        let mut id = sample_identity();
        id.device_type = DeviceType::ArtNetDmx8;
        let write_pkt = encode_write_node_b_settings(&id, &settings).unwrap();
        assert_eq!(write_pkt[0], 0x09);

        let mut read_resp = [0u8; 60];
        read_resp[0] = 0x85;
        read_resp[2..4].copy_from_slice(&60u16.to_be_bytes());
        read_resp[8..60].copy_from_slice(&write_pkt[20..72]);
        let decoded = decode_node_b_settings_response(&read_resp).unwrap();
        assert_eq!(decoded, settings);
    }
}
