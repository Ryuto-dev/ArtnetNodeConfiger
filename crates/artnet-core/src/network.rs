//! Network interface discovery and UDP transport (with macOS `IP_BOUND_IF` support).

use std::collections::HashMap;
use std::ffi::CStr;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use thiserror::Error;

use crate::protocol::{
    decode_ack_response, decode_basic_info_response, decode_basic_settings_response,
    decode_broadcast_search_response, decode_node_a_settings_response,
    decode_node_b_settings_response, encode_broadcast_search, encode_target_request,
    encode_write_basic_settings, encode_write_node_a_settings, encode_write_node_b_settings,
    BasicInfo, BasicSettings, DeviceIdentity, DiscoveredDevice, NodeASettings, Opcode,
    ProtocolError, CONFIG_DEST_PORT, DISCOVERY_LOCAL_PORT,
};

#[cfg(target_os = "macos")]
const MACOS_IP_BOUND_IF: libc::c_int = 25;

/// Active IPv4 network interface discovered on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkInterfaceInfo {
    pub name: String,
    pub index: u32,
    pub ipv4: Ipv4Addr,
    pub netmask: Ipv4Addr,
    pub broadcast: Option<Ipv4Addr>,
}

/// Errors produced by network/transport operations.
#[derive(Debug, Error)]
pub enum NetworkError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),

    #[error("network interface '{0}' not found or has no active IPv4 address")]
    InterfaceNotFound(String),

    #[error("timed out waiting for response from device")]
    Timeout,

    #[error("local network access blocked by OS ({0}). On macOS, verify System Settings -> Privacy & Security -> Local Network and restart the app.")]
    LocalNetworkBlocked(String),
}

/// Enumerates active, non-loopback IPv4 network interfaces on the host.
pub fn list_ipv4_interfaces() -> Result<Vec<NetworkInterfaceInfo>, NetworkError> {
    let mut raw_ptr: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` initializes `raw_ptr` and we always release it with `freeifaddrs`.
    let rc = unsafe { libc::getifaddrs(&mut raw_ptr) };
    if rc != 0 {
        return Err(NetworkError::Io(io::Error::last_os_error()));
    }

    let mut result = Vec::new();
    let mut cur = raw_ptr;
    while !cur.is_null() {
        // SAFETY: `cur` is a valid node in the linked list until `freeifaddrs` is called.
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;

        if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
            continue;
        }
        let flags = ifa.ifa_flags as i32;
        if (flags & libc::IFF_UP) == 0 || (flags & libc::IFF_LOOPBACK) != 0 {
            continue;
        }

        // SAFETY: `ifa_addr` is non-null and we check `sa_family == AF_INET` before reading `sockaddr_in`.
        let family = unsafe { (*ifa.ifa_addr).sa_family as i32 };
        if family != libc::AF_INET {
            continue;
        }

        let name = unsafe { CStr::from_ptr(ifa.ifa_name) }
            .to_string_lossy()
            .into_owned();
        let index = unsafe { libc::if_nametoindex(ifa.ifa_name) };
        if index == 0 {
            continue;
        }

        let addr_in = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
        let ipv4 = Ipv4Addr::from(u32::from_be(addr_in.sin_addr.s_addr));

        let netmask = if !ifa.ifa_netmask.is_null()
            && unsafe { (*ifa.ifa_netmask).sa_family as i32 } == libc::AF_INET
        {
            let mask_in = unsafe { &*(ifa.ifa_netmask as *const libc::sockaddr_in) };
            Ipv4Addr::from(u32::from_be(mask_in.sin_addr.s_addr))
        } else {
            Ipv4Addr::new(255, 255, 255, 0)
        };

        let broadcast = if (flags & libc::IFF_BROADCAST) != 0
            && !ifa.ifa_dstaddr.is_null()
            && unsafe { (*ifa.ifa_dstaddr).sa_family as i32 } == libc::AF_INET
        {
            let bcast_in = unsafe { &*(ifa.ifa_dstaddr as *const libc::sockaddr_in) };
            Some(Ipv4Addr::from(u32::from_be(bcast_in.sin_addr.s_addr)))
        } else {
            None
        };

        result.push(NetworkInterfaceInfo {
            name,
            index,
            ipv4,
            netmask,
            broadcast,
        });
    }

    // SAFETY: `raw_ptr` came from `getifaddrs`.
    unsafe { libc::freeifaddrs(raw_ptr) };
    Ok(result)
}

/// High-level client for ArtNet-DMX node discovery and configuration.
#[derive(Debug, Clone)]
pub struct ArtNetConfigClient {
    pub timeout: Duration,
    pub retry_interval: Duration,
    pub debug: bool,
    pub dest_port: u16,
    pub local_discovery_port: u16,
}

impl Default for ArtNetConfigClient {
    fn default() -> Self {
        Self {
            timeout: Duration::from_millis(3000),
            retry_interval: Duration::from_millis(1000),
            debug: false,
            dest_port: CONFIG_DEST_PORT,
            local_discovery_port: DISCOVERY_LOCAL_PORT,
        }
    }
}

impl ArtNetConfigClient {
    pub fn new(timeout: Duration, debug: bool) -> Self {
        Self {
            timeout,
            retry_interval: Duration::from_millis(1000),
            debug,
            dest_port: CONFIG_DEST_PORT,
            local_discovery_port: DISCOVERY_LOCAL_PORT,
        }
    }

    /// Discovers devices on the LAN using Broadcast Search (`0x01` -> `0x81`).
    pub fn discover(
        &self,
        iface_name: Option<&str>,
    ) -> Result<Vec<DiscoveredDevice>, NetworkError> {
        let (devices, _) = self.discover_with_logs(iface_name)?;
        Ok(devices)
    }

    /// Discovers devices on the LAN and returns concise TX/RX/error diagnostic logs.
    pub fn discover_with_logs(
        &self,
        iface_name: Option<&str>,
    ) -> Result<(Vec<DiscoveredDevice>, Vec<String>), NetworkError> {
        self.discover_with_cancel(iface_name, None)
    }

    /// Discovers devices on the LAN, supporting early cancellation via `cancel`.
    pub fn discover_with_cancel(
        &self,
        iface_name: Option<&str>,
        cancel: Option<&AtomicBool>,
    ) -> Result<(Vec<DiscoveredDevice>, Vec<String>), NetworkError> {
        let interfaces = resolve_target_interfaces(iface_name)?;
        let socket = create_udp_socket(self.local_discovery_port, true)?;
        socket.set_read_timeout(Some(Duration::from_millis(150)))?;

        let mut logs = Vec::new();
        if let Ok(local_addr) = socket.local_addr() {
            logs.push(format!("[SOCK] bound {local_addr}"));
        }

        let mut found: HashMap<[u8; 6], DiscoveredDevice> = HashMap::new();
        let mut known_identities: Vec<DeviceIdentity> = Vec::new();
        let rounds = (self.timeout.as_millis() / 300).clamp(3, 10) as usize;
        let mut total_sent_ok = 0usize;
        let mut saw_os_blocked = false;

        for round in 0..rounds {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                logs.push("[SEARCH] cancelled by user".to_string());
                break;
            }
            let pkt = encode_broadcast_search(&known_identities);
            let round_logs = if round == 0 { Some(&mut logs) } else { None };
            let (sent_ok, blocked) = self.send_across_interfaces(
                &socket,
                &interfaces,
                iface_name.is_none(),
                None,
                &pkt,
                round_logs,
            );
            total_sent_ok += sent_ok;
            saw_os_blocked |= blocked;

            let round_deadline = Instant::now() + Duration::from_millis(250);
            let mut buf = [0u8; 256];
            while Instant::now() < round_deadline {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    break;
                }
                match socket.recv_from(&mut buf) {
                    Ok((len, src)) => {
                        self.log_rx(src, &buf[..len]);
                        let matched_iface = match src {
                            SocketAddr::V4(v4) => match_interface_by_ip(&interfaces, *v4.ip()),
                            SocketAddr::V6(_) => None,
                        }
                        .or_else(|| iface_name.map(ToString::to_string));

                        if let Ok(dev) =
                            decode_broadcast_search_response(&buf[..len], matched_iface)
                        {
                            if let std::collections::hash_map::Entry::Vacant(entry) =
                                found.entry(dev.identity.mac)
                            {
                                logs.push(format!(
                                    "[RX <- {src}] {} ({}) @ {}",
                                    dev.identity.device_type.display_name(),
                                    dev.identity.mac_colon_string(),
                                    dev.ip
                                ));
                                known_identities.push(dev.identity);
                                entry.insert(dev);
                            }
                        }
                    }
                    Err(e)
                        if e.kind() == io::ErrorKind::WouldBlock
                            || e.kind() == io::ErrorKind::TimedOut =>
                    {
                        break;
                    }
                    Err(_) => break,
                }
            }

            if round == 0 && !found.is_empty() && self.timeout <= Duration::from_millis(600) {
                break;
            }
        }

        if found.is_empty() && total_sent_ok == 0 && saw_os_blocked {
            return Err(NetworkError::LocalNetworkBlocked(
                "os error 65: No route to host".to_string(),
            ));
        }

        let mut devices: Vec<DiscoveredDevice> = found.into_values().collect();
        devices.sort_by_key(|d| d.ip.octets());
        Ok((devices, logs))
    }

    /// Probes a single known IPv4 address directly via unicast (`0x01` -> `0x81`).
    pub fn discover_ip(
        &self,
        ip: Ipv4Addr,
        iface_name: Option<&str>,
    ) -> Result<Option<DiscoveredDevice>, NetworkError> {
        let (dev, _) = self.discover_ip_with_logs(ip, iface_name)?;
        Ok(dev)
    }

    /// Probes a single known IPv4 address directly via unicast and returns diagnostic logs.
    pub fn discover_ip_with_logs(
        &self,
        ip: Ipv4Addr,
        iface_name: Option<&str>,
    ) -> Result<(Option<DiscoveredDevice>, Vec<String>), NetworkError> {
        let interfaces = resolve_target_interfaces(iface_name)?;
        let socket = create_udp_socket(self.local_discovery_port, true)?;
        socket.set_read_timeout(Some(Duration::from_millis(200)))?;

        let mut logs = Vec::new();
        if let Ok(local_addr) = socket.local_addr() {
            logs.push(format!("[SOCK] bound {local_addr}"));
        }

        let pkt = encode_broadcast_search(&[]);
        let dest = SocketAddr::V4(SocketAddrV4::new(ip, self.dest_port));
        let deadline = Instant::now() + self.timeout;
        let mut next_send = Instant::now();
        let mut buf = [0u8; 256];
        let mut total_sent_ok = 0usize;
        let mut saw_os_blocked = false;
        let mut first_send = true;

        while Instant::now() < deadline {
            if Instant::now() >= next_send {
                let capture = if first_send { Some(&mut logs) } else { None };
                if ip.is_loopback() {
                    let _ = set_bound_interface(&socket, 0);
                    let (ok, blocked) = self.send_packet(&socket, "loopback", dest, &pkt, capture);
                    if ok {
                        total_sent_ok += 1;
                    }
                    saw_os_blocked |= blocked;
                } else if let Some(iface) =
                    iface_name.and_then(|n| interfaces.iter().find(|i| i.name == n))
                {
                    let _ = set_bound_interface(&socket, iface.index);
                    let (ok, blocked) = self.send_packet(&socket, &iface.name, dest, &pkt, capture);
                    if ok {
                        total_sent_ok += 1;
                    }
                    saw_os_blocked |= blocked;
                } else {
                    let (ok, blocked) = self.send_packet(&socket, "unicast", dest, &pkt, capture);
                    if ok {
                        total_sent_ok += 1;
                    }
                    saw_os_blocked |= blocked;
                }
                first_send = false;
                next_send = Instant::now() + self.retry_interval;
            }

            match socket.recv_from(&mut buf) {
                Ok((len, src)) => {
                    self.log_rx(src, &buf[..len]);
                    let matched_iface = match src {
                        SocketAddr::V4(v4) => match_interface_by_ip(&interfaces, *v4.ip()),
                        SocketAddr::V6(_) => None,
                    }
                    .or_else(|| iface_name.map(ToString::to_string));

                    if let Ok(dev) = decode_broadcast_search_response(&buf[..len], matched_iface) {
                        logs.push(format!(
                            "[RX <- {src}] {} ({}) @ {}",
                            dev.identity.device_type.display_name(),
                            dev.identity.mac_colon_string(),
                            dev.ip
                        ));
                        return Ok((Some(dev), logs));
                    }
                }
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.kind() == io::ErrorKind::TimedOut => {}
                Err(e) => return Err(NetworkError::Io(e)),
            }
        }

        if total_sent_ok == 0 && saw_os_blocked {
            return Err(NetworkError::LocalNetworkBlocked(
                "os error 65: No route to host".to_string(),
            ));
        }

        Ok((None, logs))
    }

    /// Reads hardware/firmware metadata (`0x16` -> `0x96`).
    pub fn read_basic_info(
        &self,
        identity: &DeviceIdentity,
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
    ) -> Result<BasicInfo, NetworkError> {
        let req = encode_target_request(Opcode::ReadBasicInfo, identity);
        self.transceive(&req, target_ip, iface_name, 80, |pkt| {
            decode_basic_info_response(pkt).map_err(NetworkError::Protocol)
        })
    }

    /// Reads basic network/hold settings (`0x03` -> `0x83`).
    pub fn read_basic_settings(
        &self,
        identity: &DeviceIdentity,
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
    ) -> Result<BasicSettings, NetworkError> {
        let req = encode_target_request(Opcode::ReadBasicSettings, identity);
        self.transceive(&req, target_ip, iface_name, 96, |pkt| {
            decode_basic_settings_response(pkt).map_err(NetworkError::Protocol)
        })
    }

    /// Writes basic network/hold settings (`0x07` -> `0x87`).
    pub fn write_basic_settings(
        &self,
        identity: &DeviceIdentity,
        settings: &BasicSettings,
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
    ) -> Result<(), NetworkError> {
        let req = encode_write_basic_settings(identity, settings);
        self.transceive(&req, target_ip, iface_name, 8, |pkt| {
            decode_ack_response(pkt, Opcode::WriteBasicSettings).map_err(NetworkError::Protocol)
        })
    }

    /// Reads 4-port DMX settings (`0x04` -> `0x84`).
    pub fn read_node_a_settings(
        &self,
        identity: &DeviceIdentity,
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
    ) -> Result<NodeASettings, NetworkError> {
        let req = encode_target_request(Opcode::ReadNodeASettings, identity);
        self.transceive(&req, target_ip, iface_name, 60, |pkt| {
            decode_node_a_settings_response(pkt).map_err(NetworkError::Protocol)
        })
    }

    /// Writes 4-port DMX settings (`0x08` -> `0x88`).
    pub fn write_node_a_settings(
        &self,
        identity: &DeviceIdentity,
        settings: &NodeASettings,
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
    ) -> Result<(), NetworkError> {
        let req = encode_write_node_a_settings(identity, settings)?;
        self.transceive(&req, target_ip, iface_name, 8, |pkt| {
            decode_ack_response(pkt, Opcode::WriteNodeASettings).map_err(NetworkError::Protocol)
        })
    }

    /// Reads NodeB 4-port DMX settings (`0x05` -> `0x85`, used on `ArtNet-DMX8`).
    pub fn read_node_b_settings(
        &self,
        identity: &DeviceIdentity,
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
    ) -> Result<NodeASettings, NetworkError> {
        let req = encode_target_request(Opcode::ReadNodeBSettings, identity);
        self.transceive(&req, target_ip, iface_name, 60, |pkt| {
            decode_node_b_settings_response(pkt).map_err(NetworkError::Protocol)
        })
    }

    /// Writes NodeB 4-port DMX settings (`0x09` -> `0x89`, used on `ArtNet-DMX8`).
    pub fn write_node_b_settings(
        &self,
        identity: &DeviceIdentity,
        settings: &NodeASettings,
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
    ) -> Result<(), NetworkError> {
        let req = encode_write_node_b_settings(identity, settings)?;
        self.transceive(&req, target_ip, iface_name, 8, |pkt| {
            decode_ack_response(pkt, Opcode::WriteNodeBSettings).map_err(NetworkError::Protocol)
        })
    }

    /// Commits pending configuration changes and reboots/applies on the device (`0x7E` -> `0xFE`).
    pub fn commit_reboot(
        &self,
        identity: &DeviceIdentity,
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
    ) -> Result<(), NetworkError> {
        let req = encode_target_request(Opcode::CommitReboot, identity);
        self.transceive(&req, target_ip, iface_name, 8, |pkt| {
            decode_ack_response(pkt, Opcode::CommitReboot).map_err(NetworkError::Protocol)
        })
    }

    /// Triggers factory reset (`0x7F` -> `0xFF`).
    pub fn factory_reset(
        &self,
        identity: &DeviceIdentity,
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
    ) -> Result<(), NetworkError> {
        let req = encode_target_request(Opcode::FactoryReset, identity);
        self.transceive(&req, target_ip, iface_name, 8, |pkt| {
            decode_ack_response(pkt, Opcode::FactoryReset).map_err(NetworkError::Protocol)
        })
    }

    fn transceive<T, F>(
        &self,
        request: &[u8],
        target_ip: Option<Ipv4Addr>,
        iface_name: Option<&str>,
        buf_len: usize,
        mut parser: F,
    ) -> Result<T, NetworkError>
    where
        F: FnMut(&[u8]) -> Result<T, NetworkError>,
    {
        let interfaces = resolve_target_interfaces(iface_name)?;
        let socket = create_udp_socket(0, false)?;
        socket.set_read_timeout(Some(Duration::from_millis(100)))?;

        let deadline = Instant::now() + self.timeout;
        let mut next_send = Instant::now();
        let mut buf = vec![0u8; buf_len.max(128)];

        while Instant::now() < deadline {
            if Instant::now() >= next_send {
                self.send_across_interfaces(
                    &socket,
                    &interfaces,
                    iface_name.is_none(),
                    target_ip,
                    request,
                    None,
                );
                next_send = Instant::now() + self.retry_interval;
            }

            match socket.recv_from(&mut buf) {
                Ok((len, src)) => {
                    self.log_rx(src, &buf[..len]);
                    if let Ok(parsed) = parser(&buf[..len]) {
                        return Ok(parsed);
                    }
                }
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.kind() == io::ErrorKind::TimedOut => {}
                Err(e) => return Err(NetworkError::Io(e)),
            }
        }

        Err(NetworkError::Timeout)
    }

    fn send_across_interfaces(
        &self,
        socket: &UdpSocket,
        interfaces: &[NetworkInterfaceInfo],
        clear_bound_after: bool,
        target_ip: Option<Ipv4Addr>,
        pkt: &[u8],
        mut logs: Option<&mut Vec<String>>,
    ) -> (usize, bool) {
        if let Some(ip) = target_ip {
            if ip.is_loopback() {
                let _ = set_bound_interface(socket, 0);
                let dest = SocketAddr::V4(SocketAddrV4::new(ip, self.dest_port));
                let (ok, blocked) =
                    self.send_packet(socket, "loopback", dest, pkt, logs.as_deref_mut());
                return (usize::from(ok), blocked);
            }
        }

        let dest_global = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, self.dest_port));
        let mut sent_ok = 0usize;
        let mut saw_blocked = false;

        if interfaces.is_empty() {
            if let Some(ip) = target_ip {
                let (ok, blocked) = self.send_packet(
                    socket,
                    "default",
                    SocketAddr::V4(SocketAddrV4::new(ip, self.dest_port)),
                    pkt,
                    logs.as_deref_mut(),
                );
                if ok {
                    sent_ok += 1;
                }
                saw_blocked |= blocked;
            }
            let (ok, blocked) =
                self.send_packet(socket, "default", dest_global, pkt, logs.as_deref_mut());
            if ok {
                sent_ok += 1;
            }
            saw_blocked |= blocked;
            return (sent_ok, saw_blocked);
        }

        for iface in interfaces {
            let _ = set_bound_interface(socket, iface.index);
            if let Some(ip) = target_ip {
                let (ok, blocked) = self.send_packet(
                    socket,
                    &iface.name,
                    SocketAddr::V4(SocketAddrV4::new(ip, self.dest_port)),
                    pkt,
                    logs.as_deref_mut(),
                );
                if ok {
                    sent_ok += 1;
                }
                saw_blocked |= blocked;
            }
            if let Some(bcast) = iface.broadcast {
                if bcast != Ipv4Addr::BROADCAST {
                    let (ok, blocked) = self.send_packet(
                        socket,
                        &iface.name,
                        SocketAddr::V4(SocketAddrV4::new(bcast, self.dest_port)),
                        pkt,
                        logs.as_deref_mut(),
                    );
                    if ok {
                        sent_ok += 1;
                    }
                    saw_blocked |= blocked;
                }
            }
            let (ok, blocked) =
                self.send_packet(socket, &iface.name, dest_global, pkt, logs.as_deref_mut());
            if ok {
                sent_ok += 1;
            }
            saw_blocked |= blocked;
        }

        if clear_bound_after {
            let _ = set_bound_interface(socket, 0);
        }

        (sent_ok, saw_blocked)
    }

    fn send_packet(
        &self,
        socket: &UdpSocket,
        iface_label: &str,
        dest: SocketAddr,
        bytes: &[u8],
        logs: Option<&mut Vec<String>>,
    ) -> (bool, bool) {
        self.log_tx(iface_label, dest, bytes);
        match socket.send_to(bytes, dest) {
            Ok(_) => {
                if let Some(log_buf) = logs {
                    log_buf.push(format!(
                        "[TX iface={iface_label} -> {dest}] ({} bytes)",
                        bytes.len()
                    ));
                }
                (true, false)
            }
            Err(err) => {
                if self.debug {
                    eprintln!("[TX ERR iface={iface_label} -> {dest}] {err}");
                }
                if let Some(log_buf) = logs {
                    log_buf.push(format!("[TX ERR iface={iface_label} -> {dest}] {err}"));
                }
                let blocked =
                    err.raw_os_error() == Some(65) || err.kind() == io::ErrorKind::PermissionDenied;
                (false, blocked)
            }
        }
    }

    fn log_tx(&self, iface: &str, dest: SocketAddr, bytes: &[u8]) {
        if self.debug {
            eprintln!(
                "[TX iface={iface} -> {dest}] ({} bytes) {}",
                bytes.len(),
                hex_str(bytes)
            );
        }
    }

    fn log_rx(&self, src: SocketAddr, bytes: &[u8]) {
        if self.debug {
            eprintln!("[RX <- {src}] ({} bytes) {}", bytes.len(), hex_str(bytes));
        }
    }
}

fn resolve_target_interfaces(
    iface_name: Option<&str>,
) -> Result<Vec<NetworkInterfaceInfo>, NetworkError> {
    let all = list_ipv4_interfaces()?;
    match iface_name {
        Some(name) => {
            let matched: Vec<_> = all.into_iter().filter(|i| i.name == name).collect();
            if matched.is_empty() {
                Err(NetworkError::InterfaceNotFound(name.to_string()))
            } else {
                Ok(matched)
            }
        }
        None => Ok(all),
    }
}

fn match_interface_by_ip(interfaces: &[NetworkInterfaceInfo], ip: Ipv4Addr) -> Option<String> {
    let ip_u32 = u32::from(ip);
    interfaces.iter().find_map(|iface| {
        let mask = u32::from(iface.netmask);
        let net_if = u32::from(iface.ipv4) & mask;
        if (ip_u32 & mask) == net_if {
            Some(iface.name.clone())
        } else {
            None
        }
    })
}

fn create_udp_socket(
    preferred_port: u16,
    fallback_ephemeral: bool,
) -> Result<UdpSocket, NetworkError> {
    match bind_udp_socket(preferred_port) {
        Ok(sock) => Ok(sock),
        Err(_) if fallback_ephemeral && preferred_port != 0 => {
            bind_udp_socket(0).map_err(NetworkError::Io)
        }
        Err(e) => Err(NetworkError::Io(e)),
    }
}

fn bind_udp_socket(port: u16) -> io::Result<UdpSocket> {
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    sock.set_reuse_address(true)?;
    #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "linux"))]
    {
        use std::os::fd::AsRawFd;
        let enable: libc::c_int = 1;
        // SAFETY: `sock` is a valid open socket fd and `enable` is a valid `c_int`.
        unsafe {
            libc::setsockopt(
                sock.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_REUSEPORT,
                (&enable as *const libc::c_int).cast::<libc::c_void>(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            );
        }
    }
    sock.set_broadcast(true)?;
    let addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port);
    sock.bind(&addr.into())?;
    Ok(sock.into())
}

#[cfg(target_os = "macos")]
fn set_bound_interface(socket: &UdpSocket, iface_index: u32) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let fd = socket.as_raw_fd();
    let idx = iface_index as libc::c_uint;
    // SAFETY: `fd` is an open IPv4 UDP socket and `idx` is a valid `c_uint` pointer/size.
    let rc = unsafe {
        libc::setsockopt(
            fd,
            libc::IPPROTO_IP,
            MACOS_IP_BOUND_IF,
            (&idx as *const libc::c_uint).cast::<libc::c_void>(),
            std::mem::size_of::<libc::c_uint>() as libc::socklen_t,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "macos"))]
fn set_bound_interface(_socket: &UdpSocket, _iface_index: u32) -> io::Result<()> {
    Ok(())
}

fn hex_str(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
