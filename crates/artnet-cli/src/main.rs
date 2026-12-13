use std::net::Ipv4Addr;
use std::process;
use std::time::Duration;

use artnet_core::{
    assess_basic_settings_change, list_ipv4_interfaces, ArtNetConfigClient, BasicInfo,
    BasicSettings, DiscoveredDevice, DisplayHoldTime, DmxHoldTime, IpMode, IssueSeverity,
    MergeMode, NodeASettings, PortMode,
};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

#[derive(Parser)]
#[command(name = "artnet-cli", about = "ArtNet-DMX Node Configuration CLI")]
struct Cli {
    /// Print raw TX/RX UDP packet hex dumps to stderr
    #[arg(long, global = true)]
    debug: bool,

    /// Network interface name to bind (e.g., en0, en5)
    #[arg(long, global = true)]
    iface: Option<String>,

    /// Timeout per command in milliseconds
    #[arg(long, global = true, default_value_t = 3000)]
    timeout_ms: u64,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// List active IPv4 network interfaces on this machine
    Interfaces,

    /// Discover ArtNet-DMX nodes on the LAN (read-only)
    Discover {
        /// Optional target IPv4 address for direct unicast probe
        #[arg(long)]
        ip: Option<Ipv4Addr>,
    },

    /// Inspect device info, basic settings, and 4-port NodeA settings (read-only)
    Inspect {
        /// Target device MAC address (optional if only one device is present)
        #[arg(long)]
        mac: Option<String>,

        /// Optional target IPv4 address for direct unicast probe
        #[arg(long)]
        ip: Option<Ipv4Addr>,

        /// Output full report as JSON
        #[arg(long)]
        json: bool,
    },

    /// Print the Web Config URL (http://<device-ip>)
    WebUrl {
        #[arg(long)]
        mac: Option<String>,
    },

    /// Update Basic Settings and commit/reboot (requires --apply)
    SetBasic {
        #[arg(long)]
        mac: Option<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_enum)]
        ip_mode: Option<CliIpMode>,
        #[arg(long)]
        custom_ip: Option<Ipv4Addr>,
        #[arg(long)]
        custom_mask: Option<Ipv4Addr>,
        #[arg(long)]
        custom_gateway: Option<Ipv4Addr>,
        #[arg(long, value_enum)]
        dmx_hold: Option<CliDmxHold>,
        #[arg(long, value_enum)]
        display_hold: Option<CliDisplayHold>,
        /// Required confirmation flag to send write + commit packets
        #[arg(long)]
        apply: bool,
    },

    /// Update a single DMX port (1..=4) in NodeA settings and commit/reboot (requires --apply)
    SetPort {
        #[arg(long)]
        mac: Option<String>,
        /// Port number (1..=4)
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=4))]
        port: u8,
        #[arg(long, value_enum)]
        mode: Option<CliPortMode>,
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=255))]
        universe: Option<u8>,
        #[arg(long, value_parser = clap::value_parser!(u8).range(10..=40))]
        frame_rate: Option<u8>,
        #[arg(long, value_enum)]
        merge: Option<CliMergeMode>,
        #[arg(long)]
        unicast: Option<bool>,
        #[arg(long)]
        unicast_ip: Option<Ipv4Addr>,
        /// Required confirmation flag to send write + commit packets
        #[arg(long)]
        apply: bool,
    },

    /// Trigger factory reset on the target device (requires --apply)
    Reset {
        #[arg(long)]
        mac: Option<String>,
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum CliIpMode {
    Auto2x,
    Auto10x,
    Dhcp,
    Custom,
}

impl From<CliIpMode> for IpMode {
    fn from(v: CliIpMode) -> Self {
        match v {
            CliIpMode::Auto2x => Self::Auto2x,
            CliIpMode::Auto10x => Self::Auto10x,
            CliIpMode::Dhcp => Self::Dhcp,
            CliIpMode::Custom => Self::Custom,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliDmxHold {
    Forever,
    Min10,
    Min5,
    Sec60,
    Sec30,
    Sec10,
    Off,
}

impl From<CliDmxHold> for DmxHoldTime {
    fn from(v: CliDmxHold) -> Self {
        match v {
            CliDmxHold::Forever => Self::Forever,
            CliDmxHold::Min10 => Self::Minutes10,
            CliDmxHold::Min5 => Self::Minutes5,
            CliDmxHold::Sec60 => Self::Seconds60,
            CliDmxHold::Sec30 => Self::Seconds30,
            CliDmxHold::Sec10 => Self::Seconds10,
            CliDmxHold::Off => Self::Off,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliDisplayHold {
    AlwaysOn,
    Sec10,
    Sec30,
    Min1,
    Min2,
}

impl From<CliDisplayHold> for DisplayHoldTime {
    fn from(v: CliDisplayHold) -> Self {
        match v {
            CliDisplayHold::AlwaysOn => Self::AlwaysOn,
            CliDisplayHold::Sec10 => Self::Seconds10,
            CliDisplayHold::Sec30 => Self::Seconds30,
            CliDisplayHold::Min1 => Self::Minutes1,
            CliDisplayHold::Min2 => Self::Minutes2,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliPortMode {
    Input,
    Output,
}

impl From<CliPortMode> for PortMode {
    fn from(v: CliPortMode) -> Self {
        match v {
            CliPortMode::Input => Self::Input,
            CliPortMode::Output => Self::Output,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliMergeMode {
    Off,
    Htp,
    Ltp,
    Backup,
}

impl From<CliMergeMode> for MergeMode {
    fn from(v: CliMergeMode) -> Self {
        match v {
            CliMergeMode::Off => Self::Off,
            CliMergeMode::Htp => Self::Htp,
            CliMergeMode::Ltp => Self::Ltp,
            CliMergeMode::Backup => Self::Backup,
        }
    }
}

#[derive(Serialize)]
struct InspectReport {
    device: DiscoveredDevice,
    basic_info: BasicInfo,
    basic_settings: BasicSettings,
    node_a_settings: NodeASettings,
    node_b_settings: Option<NodeASettings>,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    let client = ArtNetConfigClient::new(Duration::from_millis(cli.timeout_ms), cli.debug);
    let iface = cli.iface.as_deref();

    match cli.command {
        Commands::Interfaces => {
            let ifaces = list_ipv4_interfaces().map_err(|e| e.to_string())?;
            if ifaces.is_empty() {
                println!("No active IPv4 interfaces found.");
                return Ok(());
            }
            println!(
                "{:<10} {:<5} {:<16} {:<16} Broadcast",
                "Name", "Idx", "IPv4", "Netmask"
            );
            for i in ifaces {
                let bcast = i
                    .broadcast
                    .map(|b| b.to_string())
                    .unwrap_or_else(|| "-".to_string());
                println!(
                    "{:<10} {:<5} {:<16} {:<16} {}",
                    i.name, i.index, i.ipv4, i.netmask, bcast
                );
            }
        }
        Commands::Discover { ip } => {
            let devices = if let Some(target_ip) = ip {
                client
                    .discover_ip(target_ip, iface)
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .collect()
            } else {
                client.discover(iface).map_err(|e| e.to_string())?
            };
            if devices.is_empty() {
                println!("No devices discovered.");
                return Ok(());
            }
            println!(
                "{:<4} {:<18} {:<19} {:<16} Interface",
                "No.", "Device Type", "MAC", "IP Address"
            );
            for (idx, d) in devices.iter().enumerate() {
                println!(
                    "{:<4} {:<18} {:<19} {:<16} {}",
                    idx,
                    d.identity.device_type.display_name(),
                    d.identity.mac_colon_string(),
                    d.ip,
                    d.interface_name.as_deref().unwrap_or("-")
                );
            }
        }
        Commands::Inspect { mac, ip, json } => {
            let target = find_target(&client, iface, mac.as_deref(), ip)?;
            let target_iface = iface.or(target.interface_name.as_deref());
            let info = client
                .read_basic_info(&target.identity, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;
            let basic = client
                .read_basic_settings(&target.identity, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;
            let node_a = client
                .read_node_a_settings(&target.identity, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;
            let node_b = if target.identity.device_type.has_node_b() {
                Some(
                    client
                        .read_node_b_settings(&target.identity, Some(target.ip), target_iface)
                        .map_err(|e| e.to_string())?,
                )
            } else {
                None
            };

            if json {
                let report = InspectReport {
                    device: target,
                    basic_info: info,
                    basic_settings: basic,
                    node_a_settings: node_a,
                    node_b_settings: node_b,
                };
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else {
                print_human_report(&target, &info, &basic, &node_a, node_b.as_ref());
            }
        }
        Commands::WebUrl { mac } => {
            let target = find_target(&client, iface, mac.as_deref(), None)?;
            println!("http://{}", target.ip);
        }
        Commands::SetBasic {
            mac,
            name,
            ip_mode,
            custom_ip,
            custom_mask,
            custom_gateway,
            dmx_hold,
            display_hold,
            apply,
        } => {
            if !apply {
                return Err("Refusing to write without --apply flag.".to_string());
            }
            let target = find_target(&client, iface, mac.as_deref(), None)?;
            let target_iface = iface.or(target.interface_name.as_deref());
            let orig_basic = client
                .read_basic_settings(&target.identity, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;
            let mut basic = orig_basic.clone();

            if let Some(n) = name {
                basic.device_name = n;
            }
            if let Some(m) = ip_mode {
                basic.ip_mode = m.into();
            }
            if let Some(ip) = custom_ip {
                basic.custom_ip = ip;
            }
            if let Some(mask) = custom_mask {
                basic.custom_subnet_mask = mask;
            }
            if let Some(gw) = custom_gateway {
                basic.custom_gateway = gw;
            }
            if let Some(dh) = dmx_hold {
                basic.dmx_hold_time = dh.into();
            }
            if let Some(disp) = display_hold {
                basic.display_hold_time = disp.into();
            }

            let ifaces = list_ipv4_interfaces().map_err(|e| e.to_string())?;
            let safety = assess_basic_settings_change(
                target.identity.device_type,
                &orig_basic,
                &basic,
                &ifaces,
            );
            for issue in &safety.issues {
                match issue.severity {
                    IssueSeverity::Error => eprintln!("[ERROR:{}] {}", issue.code, issue.detail),
                    IssueSeverity::Warning => eprintln!("[WARN:{}] {}", issue.code, issue.detail),
                }
            }
            if !safety.valid {
                return Err("Refusing to apply invalid IP/basic configuration.".to_string());
            }
            if let Some(suggested) = safety.suggested_host_ip {
                eprintln!(
                    "Hint: To reach the device after reboot, set your Mac NIC to {suggested}."
                );
            }

            client
                .write_basic_settings(&target.identity, &basic, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;
            client
                .commit_reboot(&target.identity, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;
            println!(
                "Updated Basic Settings and committed reboot on {}.",
                target.identity.mac_colon_string()
            );
        }
        Commands::SetPort {
            mac,
            port,
            mode,
            universe,
            frame_rate,
            merge,
            unicast,
            unicast_ip,
            apply,
        } => {
            if !apply {
                return Err("Refusing to write without --apply flag.".to_string());
            }
            let target = find_target(&client, iface, mac.as_deref(), None)?;
            let target_iface = iface.or(target.interface_name.as_deref());
            let mut node_a = client
                .read_node_a_settings(&target.identity, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;

            let p = &mut node_a.ports[(port - 1) as usize];
            if let Some(m) = mode {
                p.mode = m.into();
            }
            if let Some(u) = universe {
                p.universe = u;
            }
            if let Some(fr) = frame_rate {
                p.frame_rate = fr;
            }
            if let Some(mg) = merge {
                p.merge = mg.into();
            }
            if let Some(uc) = unicast {
                p.unicast_enabled = uc;
            }
            if let Some(uip) = unicast_ip {
                p.unicast_ip = uip;
            }

            client
                .write_node_a_settings(&target.identity, &node_a, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;
            client
                .commit_reboot(&target.identity, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;
            println!(
                "Updated DMX Port {port} and committed reboot on {}.",
                target.identity.mac_colon_string()
            );
        }
        Commands::Reset { mac, apply } => {
            if !apply {
                return Err("Refusing to factory reset without --apply flag.".to_string());
            }
            let target = find_target(&client, iface, mac.as_deref(), None)?;
            let target_iface = iface.or(target.interface_name.as_deref());
            client
                .factory_reset(&target.identity, Some(target.ip), target_iface)
                .map_err(|e| e.to_string())?;
            println!(
                "Factory reset sent to {}.",
                target.identity.mac_colon_string()
            );
        }
    }

    Ok(())
}

fn find_target(
    client: &ArtNetConfigClient,
    iface: Option<&str>,
    mac_filter: Option<&str>,
    ip_filter: Option<Ipv4Addr>,
) -> Result<DiscoveredDevice, String> {
    let devices = if let Some(ip) = ip_filter {
        client
            .discover_ip(ip, iface)
            .map_err(|e| e.to_string())?
            .into_iter()
            .collect()
    } else {
        client.discover(iface).map_err(|e| e.to_string())?
    };
    if devices.is_empty() {
        return Err("No ArtNet-DMX devices found on the network.".to_string());
    }
    match mac_filter {
        Some(filter) => {
            let norm = normalize_mac(filter);
            devices
                .into_iter()
                .find(|d| normalize_mac(&d.identity.mac_colon_string()) == norm)
                .ok_or_else(|| format!("Device with MAC '{filter}' not found."))
        }
        None => {
            if devices.len() > 1 {
                eprintln!("Multiple devices found; selecting the first one. Pass --mac to choose a specific device.");
            }
            Ok(devices.into_iter().next().unwrap())
        }
    }
}

fn normalize_mac(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn print_human_report(
    dev: &DiscoveredDevice,
    info: &BasicInfo,
    basic: &BasicSettings,
    node_a: &NodeASettings,
    node_b: Option<&NodeASettings>,
) {
    println!("=== Discovered Device ===");
    println!("Type       : {}", dev.identity.device_type);
    println!("MAC        : {}", dev.identity.mac_colon_string());
    println!("IP Address : {}", dev.ip);
    println!(
        "Interface  : {}",
        dev.interface_name.as_deref().unwrap_or("-")
    );
    println!("Web Config : http://{}", dev.ip);
    println!();
    println!("=== Basic Information ===");
    println!("Serial No. : {}", info.serial_number);
    println!("Hardware   : {}", info.hardware_version);
    println!("Firmware   : {}", info.firmware_version);
    println!("Module     : {}", info.module_name);
    println!();
    println!("=== Basic Settings ===");
    println!("Device Name    : {}", basic.device_name);
    println!("DMX Hold Time  : {}", basic.dmx_hold_time.label());
    println!("Display Hold   : {}", basic.display_hold_time.label());
    if dev.identity.device_type.has_rdm() {
        println!(
            "RDM Enable     : {}",
            if basic.reserved_22 != 0 { "On" } else { "Off" }
        );
    }
    println!("IP Mode        : {}", basic.ip_mode.label());
    println!(
        "Active Net     : {} / {} (GW {})",
        basic.active_ip, basic.active_subnet_mask, basic.active_gateway
    );
    println!(
        "Custom Net     : {} / {} (GW {})",
        basic.custom_ip, basic.custom_subnet_mask, basic.custom_gateway
    );
    println!();
    println!("=== NodeA DMX Ports ===");
    let port_count = dev.identity.device_type.node_a_port_count();
    for (idx, p) in node_a.ports.iter().take(port_count).enumerate() {
        let (sub, uni) = p.artnet_subnet_universe();
        println!(
            "DMX {} | Mode: {:<6} | Universe: {:>3} ({:X}-{:X}) | Merge: {:<6} | Rate: {:>2} Hz | Unicast: {:<3} ({})",
            idx + 1,
            p.mode.label(),
            p.universe,
            sub,
            uni,
            p.merge.label(),
            p.frame_rate,
            if p.unicast_enabled { "ON" } else { "OFF" },
            p.unicast_ip
        );
    }
    if let Some(nb) = node_b {
        println!();
        println!("=== NodeB DMX Ports ===");
        for (idx, p) in nb.ports.iter().enumerate() {
            let (sub, uni) = p.artnet_subnet_universe();
            println!(
                "DMX {} | Mode: {:<6} | Universe: {:>3} ({:X}-{:X}) | Merge: {:<6} | Rate: {:>2} Hz | Unicast: {:<3} ({})",
                idx + 5,
                p.mode.label(),
                p.universe,
                sub,
                uni,
                p.merge.label(),
                p.frame_rate,
                if p.unicast_enabled { "ON" } else { "OFF" },
                p.unicast_ip
            );
        }
    }
}
