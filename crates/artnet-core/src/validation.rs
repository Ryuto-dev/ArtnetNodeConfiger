//! IP safety validation and lockout/brick-prevention checks.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

use crate::network::NetworkInterfaceInfo;
use crate::protocol::{BasicSettings, DeviceType, IpMode};

/// Severity of a validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IssueSeverity {
    Error,
    Warning,
}

/// Structured validation finding suitable for localized UI display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub severity: IssueSeverity,
    pub code: String,
    pub detail: String,
}

/// Result of assessing proposed BasicSettings against IP safety rules and host NICs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpSafetyAssessment {
    pub valid: bool,
    pub ip_changed: bool,
    pub reachable_from_host: bool,
    pub suggested_host_ip: Option<Ipv4Addr>,
    pub issues: Vec<ValidationIssue>,
}

/// Checks whether `mask` is a contiguous IPv4 subnet mask with prefix length `/1..=/30`.
pub fn is_valid_subnet_mask(mask: Ipv4Addr) -> bool {
    let bits = u32::from(mask);
    if bits == 0 || bits == u32::MAX {
        return false;
    }
    let ones = bits.leading_ones();
    if !(1..=30).contains(&ones) {
        return false;
    }
    let expected = !0u32 << (32 - ones);
    bits == expected
}

/// Validates that `ip` is a usable unicast host address within `mask`.
pub fn validate_host_ipv4(ip: Ipv4Addr, mask: Ipv4Addr) -> Result<(), &'static str> {
    if !is_valid_subnet_mask(mask) {
        return Err("invalid_subnet_mask");
    }
    let raw = u32::from(ip);
    let mask_raw = u32::from(mask);
    let octets = ip.octets();

    if ip.is_unspecified() {
        return Err("ip_unspecified");
    }
    if ip == Ipv4Addr::BROADCAST {
        return Err("ip_broadcast");
    }
    if octets[0] == 127 {
        return Err("ip_loopback");
    }
    if octets[0] >= 224 {
        return Err("ip_multicast_or_reserved");
    }

    let host_bits = raw & !mask_raw;
    let host_mask = !mask_raw;
    if host_bits == 0 {
        return Err("ip_is_network_address");
    }
    if host_bits == host_mask {
        return Err("ip_is_subnet_broadcast");
    }
    Ok(())
}

/// Validates a gateway address (`0.0.0.0` is allowed to mean no gateway).
pub fn validate_gateway(
    gw: Ipv4Addr,
    host_ip: Ipv4Addr,
    mask: Ipv4Addr,
) -> Result<(), &'static str> {
    if gw.is_unspecified() {
        return Ok(());
    }
    validate_host_ipv4(gw, mask).map_err(|_| "invalid_gateway")?;
    if gw == host_ip {
        return Err("gateway_equals_host_ip");
    }
    let mask_raw = u32::from(mask);
    if (u32::from(gw) & mask_raw) != (u32::from(host_ip) & mask_raw) {
        return Err("gateway_outside_subnet");
    }
    Ok(())
}

/// Suggests an unused host IP on the same subnet as `device_ip`/`mask` for the user's Mac NIC.
pub fn suggest_host_ip_in_subnet(device_ip: Ipv4Addr, mask: Ipv4Addr) -> Option<Ipv4Addr> {
    if validate_host_ipv4(device_ip, mask).is_err() {
        return None;
    }
    let mask_raw = u32::from(mask);
    let net = u32::from(device_ip) & mask_raw;
    let host_mask = !mask_raw;
    let current_host = u32::from(device_ip) & host_mask;

    for candidate_host in [2u32, 10, 100, 1] {
        if candidate_host < host_mask && candidate_host != current_host {
            return Some(Ipv4Addr::from(net | candidate_host));
        }
    }
    let alt = if current_host == 1 { 2 } else { 1 };
    if alt < host_mask {
        Some(Ipv4Addr::from(net | alt))
    } else {
        None
    }
}

/// Assesses proposed `BasicSettings` for invalid IP config, host conflicts, or lockout risk.
pub fn assess_basic_settings_change(
    device_type: DeviceType,
    original: &BasicSettings,
    proposed: &BasicSettings,
    host_interfaces: &[NetworkInterfaceInfo],
) -> IpSafetyAssessment {
    let mut issues = Vec::new();
    let trimmed_name = proposed.device_name.trim();
    if trimmed_name.is_empty() {
        issues.push(issue_err(
            "device_name_empty",
            "Device name cannot be empty.",
        ));
    } else if proposed.device_name.len() > 31 {
        issues.push(issue_err(
            "device_name_too_long",
            "Device name must be 31 ASCII bytes or fewer.",
        ));
    } else if !proposed
        .device_name
        .bytes()
        .all(|b| (0x20..=0x7E).contains(&b))
    {
        issues.push(issue_err(
            "device_name_non_ascii",
            "Device name must contain only printable ASCII characters.",
        ));
    }

    let ip_changed = original.ip_mode != proposed.ip_mode
        || (proposed.ip_mode == IpMode::Custom
            && (original.custom_ip != proposed.custom_ip
                || original.custom_subnet_mask != proposed.custom_subnet_mask
                || original.custom_gateway != proposed.custom_gateway))
        || (device_type.has_node_b() && original.node_b_custom_net != proposed.node_b_custom_net);

    let mut reachable_from_host = true;
    let mut suggested_host_ip = None;

    match proposed.ip_mode {
        IpMode::Custom => {
            if !is_valid_subnet_mask(proposed.custom_subnet_mask) {
                issues.push(issue_err(
                    "invalid_subnet_mask",
                    format!(
                        "Subnet mask {} is not a valid contiguous CIDR mask (/1–/30).",
                        proposed.custom_subnet_mask
                    ),
                ));
            } else if let Err(code) =
                validate_host_ipv4(proposed.custom_ip, proposed.custom_subnet_mask)
            {
                issues.push(issue_err(
                    code,
                    format!(
                        "Custom IP {} is invalid for subnet mask {}.",
                        proposed.custom_ip, proposed.custom_subnet_mask
                    ),
                ));
            } else if let Err(code) = validate_gateway(
                proposed.custom_gateway,
                proposed.custom_ip,
                proposed.custom_subnet_mask,
            ) {
                issues.push(issue_err(
                    code,
                    format!(
                        "Gateway {} is invalid for {}/{}.",
                        proposed.custom_gateway, proposed.custom_ip, proposed.custom_subnet_mask
                    ),
                ));
            }

            if host_interfaces
                .iter()
                .any(|iface| iface.ipv4 == proposed.custom_ip)
            {
                issues.push(issue_err(
                    "ip_collision_with_host",
                    format!(
                        "Custom IP {} conflicts with this Mac's own network interface IP.",
                        proposed.custom_ip
                    ),
                ));
            }

            if device_type.has_node_b() {
                let (nb_ip, nb_mask, nb_gw) = proposed.node_b_custom_network();
                if !is_valid_subnet_mask(nb_mask) {
                    issues.push(issue_err(
                        "node_b_invalid_subnet_mask",
                        format!("NodeB subnet mask {nb_mask} is invalid."),
                    ));
                } else if let Err(code) = validate_host_ipv4(nb_ip, nb_mask) {
                    issues.push(issue_err(
                        code,
                        format!("NodeB Custom IP {nb_ip} is invalid for mask {nb_mask}."),
                    ));
                } else if let Err(code) = validate_gateway(nb_gw, nb_ip, nb_mask) {
                    issues.push(issue_err(
                        code,
                        format!("NodeB Gateway {nb_gw} is invalid for {nb_ip}/{nb_mask}."),
                    ));
                }
                if nb_ip == proposed.custom_ip {
                    issues.push(issue_err(
                        "node_a_node_b_ip_collision",
                        "NodeA and NodeB cannot share the same IP address.",
                    ));
                }
            }

            if is_valid_subnet_mask(proposed.custom_subnet_mask)
                && validate_host_ipv4(proposed.custom_ip, proposed.custom_subnet_mask).is_ok()
                && !host_interfaces.is_empty()
            {
                let in_same_subnet = host_interfaces.iter().any(|iface| {
                    let mask = u32::from(proposed.custom_subnet_mask) & u32::from(iface.netmask);
                    (u32::from(iface.ipv4) & mask) == (u32::from(proposed.custom_ip) & mask)
                });
                if !in_same_subnet {
                    reachable_from_host = false;
                    suggested_host_ip =
                        suggest_host_ip_in_subnet(proposed.custom_ip, proposed.custom_subnet_mask);
                    issues.push(issue_warn(
                        "cross_subnet_change",
                        format!(
                            "New IP {} ({}) is outside all active Mac IPv4 subnets. Web Config and unicast will be unreachable until Mac IP is adjusted.",
                            proposed.custom_ip, proposed.custom_subnet_mask
                        ),
                    ));
                }
            }
        }
        IpMode::Auto2x => {
            if !host_interfaces.is_empty()
                && !host_interfaces.iter().any(|i| i.ipv4.octets()[0] == 2)
            {
                reachable_from_host = false;
                suggested_host_ip = Some(Ipv4Addr::new(2, 100, 10, 2));
                issues.push(issue_warn(
                    "auto_ip_subnet_mismatch",
                    "Device will use 2.x.x.x/8, while this Mac currently has no 2.x.x.x interface.",
                ));
            }
        }
        IpMode::Auto10x => {
            if !host_interfaces.is_empty()
                && !host_interfaces.iter().any(|i| i.ipv4.octets()[0] == 10)
            {
                reachable_from_host = false;
                suggested_host_ip = Some(Ipv4Addr::new(10, 100, 10, 2));
                issues.push(issue_warn(
                    "auto_ip_subnet_mismatch",
                    "Device will use 10.x.x.x/8, while this Mac currently has no 10.x.x.x interface.",
                ));
            }
        }
        IpMode::Dhcp => {
            if original.ip_mode != IpMode::Dhcp {
                issues.push(issue_warn(
                    "dhcp_without_server_risk",
                    "Switching to DHCP without a DHCP server on the cable may cause the node IP to change or fall back.",
                ));
            }
        }
    }

    let valid = !issues.iter().any(|i| i.severity == IssueSeverity::Error);
    IpSafetyAssessment {
        valid,
        ip_changed,
        reachable_from_host,
        suggested_host_ip,
        issues,
    }
}

fn issue_err(code: &str, detail: impl Into<String>) -> ValidationIssue {
    ValidationIssue {
        severity: IssueSeverity::Error,
        code: code.to_string(),
        detail: detail.into(),
    }
}

fn issue_warn(code: &str, detail: impl Into<String>) -> ValidationIssue {
    ValidationIssue {
        severity: IssueSeverity::Warning,
        code: code.to_string(),
        detail: detail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{DisplayHoldTime, DmxHoldTime};

    fn sample_basic(mode: IpMode, ip: Ipv4Addr, mask: Ipv4Addr, gw: Ipv4Addr) -> BasicSettings {
        BasicSettings {
            device_name: "ArtNetNode".to_string(),
            dmx_hold_time: DmxHoldTime::Forever,
            display_hold_time: DisplayHoldTime::Minutes2,
            reserved_22: 0,
            ip_mode: mode,
            active_ip: ip,
            active_subnet_mask: mask,
            active_gateway: gw,
            custom_ip: ip,
            custom_subnet_mask: mask,
            custom_gateway: gw,
            node_b_active_net: [2, 168, 0, 9, 255, 0, 0, 0, 0, 0, 0, 0],
            node_b_custom_net: [2, 168, 0, 9, 255, 0, 0, 0, 0, 0, 0, 0],
            trailing_padding: [0, 0],
        }
    }

    fn host_en4() -> Vec<NetworkInterfaceInfo> {
        vec![NetworkInterfaceInfo {
            name: "en4".to_string(),
            index: 24,
            ipv4: Ipv4Addr::new(2, 100, 10, 2),
            netmask: Ipv4Addr::new(255, 0, 0, 0),
            broadcast: Some(Ipv4Addr::new(2, 255, 255, 255)),
        }]
    }

    #[test]
    fn validates_subnet_masks() {
        assert!(is_valid_subnet_mask(Ipv4Addr::new(255, 0, 0, 0)));
        assert!(is_valid_subnet_mask(Ipv4Addr::new(255, 255, 255, 0)));
        assert!(is_valid_subnet_mask(Ipv4Addr::new(255, 255, 224, 0)));
        assert!(!is_valid_subnet_mask(Ipv4Addr::new(0, 0, 0, 0)));
        assert!(!is_valid_subnet_mask(Ipv4Addr::new(255, 255, 255, 255)));
        assert!(!is_valid_subnet_mask(Ipv4Addr::new(255, 0, 255, 0)));
    }

    #[test]
    fn rejects_network_broadcast_and_host_collision_ips() {
        let orig = sample_basic(
            IpMode::Custom,
            Ipv4Addr::new(2, 100, 10, 1),
            Ipv4Addr::new(255, 0, 0, 0),
            Ipv4Addr::new(0, 0, 0, 0),
        );

        // Collision with Mac en4 (2.100.10.2)
        let mut collide = orig.clone();
        collide.custom_ip = Ipv4Addr::new(2, 100, 10, 2);
        let res =
            assess_basic_settings_change(DeviceType::ArtNetDmx4, &orig, &collide, &host_en4());
        assert!(!res.valid);
        assert!(res
            .issues
            .iter()
            .any(|i| i.code == "ip_collision_with_host"));

        // Subnet broadcast (192.168.1.255 / 24)
        let mut bcast = orig.clone();
        bcast.custom_ip = Ipv4Addr::new(192, 168, 1, 255);
        bcast.custom_subnet_mask = Ipv4Addr::new(255, 255, 255, 0);
        let res2 = assess_basic_settings_change(DeviceType::ArtNetDmx4, &orig, &bcast, &host_en4());
        assert!(!res2.valid);
        assert!(res2
            .issues
            .iter()
            .any(|i| i.code == "ip_is_subnet_broadcast"));
    }

    #[test]
    fn warns_and_suggests_host_ip_on_cross_subnet_change() {
        let orig = sample_basic(
            IpMode::Custom,
            Ipv4Addr::new(2, 100, 10, 1),
            Ipv4Addr::new(255, 0, 0, 0),
            Ipv4Addr::new(0, 0, 0, 0),
        );
        let mut cross = orig.clone();
        cross.custom_ip = Ipv4Addr::new(192, 168, 1, 50);
        cross.custom_subnet_mask = Ipv4Addr::new(255, 255, 255, 0);
        cross.custom_gateway = Ipv4Addr::new(192, 168, 1, 1);

        let res = assess_basic_settings_change(DeviceType::ArtNetDmx4, &orig, &cross, &host_en4());
        assert!(res.valid);
        assert!(res.ip_changed);
        assert!(!res.reachable_from_host);
        assert_eq!(res.suggested_host_ip, Some(Ipv4Addr::new(192, 168, 1, 2)));
        assert!(res.issues.iter().any(|i| i.code == "cross_subnet_change"));
    }

    #[test]
    fn checks_gateway_and_node_b_collisions() {
        let orig = sample_basic(
            IpMode::Custom,
            Ipv4Addr::new(2, 100, 10, 1),
            Ipv4Addr::new(255, 0, 0, 0),
            Ipv4Addr::new(0, 0, 0, 0),
        );
        let mut bad_gw = orig.clone();
        bad_gw.custom_gateway = Ipv4Addr::new(10, 0, 0, 1);
        let res = assess_basic_settings_change(DeviceType::ArtNetDmx4, &orig, &bad_gw, &host_en4());
        assert!(!res.valid);
        assert!(res
            .issues
            .iter()
            .any(|i| i.code == "gateway_outside_subnet"));

        let mut dmx8_collide = orig.clone();
        dmx8_collide.set_node_b_custom_network(
            Ipv4Addr::new(2, 100, 10, 1),
            Ipv4Addr::new(255, 0, 0, 0),
            Ipv4Addr::new(0, 0, 0, 0),
        );
        let res8 =
            assess_basic_settings_change(DeviceType::ArtNetDmx8, &orig, &dmx8_collide, &host_en4());
        assert!(!res8.valid);
        assert!(res8
            .issues
            .iter()
            .any(|i| i.code == "node_a_node_b_ip_collision"));
    }
}
