//! `artnet-core` — clean-room discovery & configuration protocol for ArtNet-DMX nodes.

pub mod crc;
pub mod network;
pub mod protocol;
pub mod validation;

pub use crc::{crc16_modbus, crc16_modbus_be};
pub use network::{list_ipv4_interfaces, ArtNetConfigClient, NetworkError, NetworkInterfaceInfo};
pub use protocol::{
    decode_ack_response, decode_basic_info_response, decode_basic_settings_response,
    decode_broadcast_search_response, decode_node_a_settings_response,
    decode_node_b_settings_response, encode_broadcast_search, encode_target_request,
    encode_write_basic_settings, encode_write_node_a_settings, encode_write_node_b_settings,
    BasicInfo, BasicSettings, DeviceIdentity, DeviceType, DiscoveredDevice, DisplayHoldTime,
    DmxHoldTime, DmxPortConfig, IpMode, MergeMode, NodeASettings, Opcode, PortMode, ProtocolError,
    CONFIG_DEST_PORT, DISCOVERY_LOCAL_PORT,
};
pub use validation::{
    assess_basic_settings_change, is_valid_subnet_mask, suggest_host_ip_in_subnet,
    validate_gateway, validate_host_ipv4, IpSafetyAssessment, IssueSeverity, ValidationIssue,
};
