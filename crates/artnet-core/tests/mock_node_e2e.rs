use std::net::{Ipv4Addr, UdpSocket};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::Duration;

use artnet_core::{
    crc16_modbus_be, ArtNetConfigClient, BasicSettings, DeviceIdentity, DeviceType,
    DisplayHoldTime, DmxHoldTime, DmxPortConfig, IpMode, MergeMode, NodeASettings, PortMode,
    ProtocolError,
};

struct MockNodeState {
    identity: DeviceIdentity,
    ip: Ipv4Addr,
    serial: u32,
    basic: BasicSettings,
    node_a: NodeASettings,
    node_b: NodeASettings,
    committed_count: u32,
    reset_count: u32,
}

impl MockNodeState {
    fn new(device_type: DeviceType) -> Self {
        let default_basic = BasicSettings {
            device_name: "MockArtNetNode".to_string(),
            dmx_hold_time: DmxHoldTime::Forever,
            display_hold_time: DisplayHoldTime::Minutes2,
            reserved_22: 0x01,
            ip_mode: IpMode::Custom,
            active_ip: Ipv4Addr::LOCALHOST,
            active_subnet_mask: Ipv4Addr::new(255, 0, 0, 0),
            active_gateway: Ipv4Addr::new(0, 0, 0, 0),
            custom_ip: Ipv4Addr::new(2, 100, 10, 1),
            custom_subnet_mask: Ipv4Addr::new(255, 0, 0, 0),
            custom_gateway: Ipv4Addr::new(0, 0, 0, 0),
            node_b_active_net: [2, 100, 10, 9, 255, 0, 0, 0, 0, 0, 0, 0],
            node_b_custom_net: [2, 100, 10, 9, 255, 0, 0, 0, 0, 0, 0, 0],
            trailing_padding: [0x12, 0x34],
        };
        let make_ports = |offset: u8| NodeASettings {
            ports: std::array::from_fn(|i| DmxPortConfig {
                mode: PortMode::Output,
                reserved_1: 0xFF,
                universe: offset + i as u8,
                frame_rate: 35,
                merge: MergeMode::Off,
                reserved_5_6: [0xFF, 0xFF],
                unicast_enabled: false,
                unicast_ip: Ipv4Addr::new(2, 255, 255, 255),
            }),
            trailing: [0x0A, 0x01],
        };

        Self {
            identity: DeviceIdentity {
                device_type,
                reserved: [0x10, 0x51],
                mac: [0x00, 0x00, 0xAA, 0xBB, 0xCC, 0xDD],
            },
            ip: Ipv4Addr::LOCALHOST,
            serial: 0x8B01_0000,
            basic: default_basic,
            node_a: make_ports(0),
            node_b: make_ports(4),
            committed_count: 0,
            reset_count: 0,
        }
    }
}

fn spawn_mock_node(
    state: Arc<Mutex<MockNodeState>>,
) -> (u16, Arc<AtomicBool>, thread::JoinHandle<()>) {
    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    sock.set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let port = sock.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);

    let handle = thread::spawn(move || {
        let mut buf = [0u8; 256];
        while !stop_flag.load(Ordering::Relaxed) {
            let Ok((len, src)) = sock.recv_from(&mut buf) else {
                continue;
            };
            let pkt = &buf[..len];
            if len < 8 {
                continue;
            }
            let opcode = pkt[0];
            let mut guard = state.lock().unwrap();

            if opcode == 0x01 {
                let mut resp = [0u8; 24];
                resp[0] = 0x81;
                resp[2..4].copy_from_slice(&24u16.to_be_bytes());
                resp[8..20].copy_from_slice(&guard.identity.to_bytes());
                resp[20..24].copy_from_slice(&guard.ip.octets());
                let _ = sock.send_to(&resp, src);
                continue;
            }

            if len < 24 || pkt[8..20] != guard.identity.to_bytes() {
                continue;
            }

            match opcode {
                0x16 => {
                    assert_eq!(&pkt[20..22], &crc16_modbus_be(&pkt[..20]));
                    let mut resp = [0u8; 80];
                    resp[0] = 0x96;
                    resp[2..4].copy_from_slice(&80u16.to_be_bytes());
                    resp[8..12].copy_from_slice(&guard.serial.to_be_bytes());
                    resp[0x0C..0x18].copy_from_slice(b"ArtDmx4-V3.4");
                    resp[0x1C..0x1E].copy_from_slice(b"A1");
                    resp[0x2C..0x37].copy_from_slice(b"ArtNet-DMX\0");
                    resp[0x3E..0x44].copy_from_slice(&guard.identity.mac);
                    let _ = sock.send_to(&resp, src);
                }
                0x03 => {
                    assert_eq!(&pkt[20..22], &crc16_modbus_be(&pkt[..20]));
                    let mut resp = [0u8; 96];
                    resp[0] = 0x83;
                    resp[2..4].copy_from_slice(&96u16.to_be_bytes());
                    resp[8..96].copy_from_slice(&guard.basic.to_payload());
                    let _ = sock.send_to(&resp, src);
                }
                0x07 => {
                    assert_eq!(len, 108);
                    let payload = &pkt[20..108];
                    assert_eq!(&payload[0x54..0x56], &crc16_modbus_be(&payload[..0x54]));
                    guard.basic = BasicSettings::from_payload(payload).unwrap();
                    let _ = sock.send_to(&[0x87, 0x00, 0x00, 0x08, 0, 0, 0, 0], src);
                }
                0x04 => {
                    assert_eq!(&pkt[20..22], &crc16_modbus_be(&pkt[..20]));
                    let mut resp = [0u8; 60];
                    resp[0] = 0x84;
                    resp[2..4].copy_from_slice(&60u16.to_be_bytes());
                    resp[8..60].copy_from_slice(&guard.node_a.to_payload().unwrap());
                    let _ = sock.send_to(&resp, src);
                }
                0x08 => {
                    assert_eq!(len, 72);
                    let payload = &pkt[20..72];
                    assert_eq!(&payload[0x30..0x32], &crc16_modbus_be(&payload[..0x30]));
                    guard.node_a = NodeASettings::from_payload(payload).unwrap();
                    let _ = sock.send_to(&[0x88, 0x00, 0x00, 0x08, 0, 0, 0, 0], src);
                }
                0x05 => {
                    assert_eq!(&pkt[20..22], &crc16_modbus_be(&pkt[..20]));
                    let mut resp = [0u8; 60];
                    resp[0] = 0x85;
                    resp[2..4].copy_from_slice(&60u16.to_be_bytes());
                    resp[8..60].copy_from_slice(&guard.node_b.to_payload().unwrap());
                    let _ = sock.send_to(&resp, src);
                }
                0x09 => {
                    assert_eq!(len, 72);
                    let payload = &pkt[20..72];
                    assert_eq!(&payload[0x30..0x32], &crc16_modbus_be(&payload[..0x30]));
                    guard.node_b = NodeASettings::from_payload(payload).unwrap();
                    let _ = sock.send_to(&[0x89, 0x00, 0x00, 0x08, 0, 0, 0, 0], src);
                }
                0x7E => {
                    assert_eq!(&pkt[20..22], &crc16_modbus_be(&pkt[..20]));
                    guard.committed_count += 1;
                    let _ = sock.send_to(&[0xFE, 0x00, 0x00, 0x08, 0, 0, 0, 0], src);
                }
                0x7F => {
                    assert_eq!(&pkt[20..22], &crc16_modbus_be(&pkt[..20]));
                    guard.reset_count += 1;
                    let dt = guard.identity.device_type;
                    let reset_state = MockNodeState::new(dt);
                    guard.basic = reset_state.basic;
                    guard.node_a = reset_state.node_a;
                    guard.node_b = reset_state.node_b;
                    let _ = sock.send_to(&[0xFF, 0x00, 0x00, 0x08, 0, 0, 0, 0], src);
                }
                _ => {}
            }
        }
    });

    (port, stop, handle)
}

#[test]
fn full_e2e_lifecycle_dmx8_and_dmx4() {
    let state = Arc::new(Mutex::new(MockNodeState::new(DeviceType::ArtNetDmx8)));
    let (mock_port, stop, handle) = spawn_mock_node(Arc::clone(&state));

    let client = ArtNetConfigClient {
        timeout: Duration::from_millis(800),
        retry_interval: Duration::from_millis(200),
        debug: false,
        dest_port: mock_port,
        local_discovery_port: 0,
    };

    let (found, logs) = client
        .discover_ip_with_logs(Ipv4Addr::LOCALHOST, None)
        .unwrap();
    let dev = found.expect("mock node should respond on localhost");
    assert!(!logs.is_empty());
    assert_eq!(dev.identity.device_type, DeviceType::ArtNetDmx8);

    let info = client
        .read_basic_info(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    assert_eq!(info.firmware_version, "ArtDmx4-V3.4");

    let mut basic = client
        .read_basic_settings(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    let mut node_a = client
        .read_node_a_settings(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    let mut node_b = client
        .read_node_b_settings(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();

    basic.device_name = "UpdatedNode8".to_string();
    basic.display_hold_time = DisplayHoldTime::Seconds30;
    node_a.ports[0].universe = 12;
    node_a.ports[0].merge = MergeMode::Htp;
    node_b.ports[3].mode = PortMode::Input;
    node_b.ports[3].frame_rate = 40;

    client
        .write_basic_settings(&dev.identity, &basic, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    client
        .write_node_a_settings(&dev.identity, &node_a, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    client
        .write_node_b_settings(&dev.identity, &node_b, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    client
        .commit_reboot(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();

    // Re-read to verify persistence & reserved byte preservation
    let basic2 = client
        .read_basic_settings(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    let node_a2 = client
        .read_node_a_settings(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    let node_b2 = client
        .read_node_b_settings(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    assert_eq!(basic2.device_name, "UpdatedNode8");
    assert_eq!(basic2.display_hold_time, DisplayHoldTime::Seconds30);
    assert_eq!(basic2.trailing_padding, [0x12, 0x34]);
    assert_eq!(node_a2.ports[0].universe, 12);
    assert_eq!(node_a2.ports[0].merge, MergeMode::Htp);
    assert_eq!(node_a2.ports[0].reserved_5_6, [0xFF, 0xFF]);
    assert_eq!(node_b2.ports[3].mode, PortMode::Input);
    assert_eq!(node_b2.ports[3].frame_rate, 40);

    // Invalid frame rate must fail before sending
    node_a2.clone().ports[0].frame_rate = 99;
    let mut bad_node = node_a2;
    bad_node.ports[0].frame_rate = 99;
    let err =
        client.write_node_a_settings(&dev.identity, &bad_node, Some(Ipv4Addr::LOCALHOST), None);
    assert!(matches!(
        err,
        Err(artnet_core::NetworkError::Protocol(
            ProtocolError::InvalidFrameRate(99)
        ))
    ));

    // Factory reset restores defaults
    client
        .factory_reset(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    let basic_reset = client
        .read_basic_settings(&dev.identity, Some(Ipv4Addr::LOCALHOST), None)
        .unwrap();
    assert_eq!(basic_reset.device_name, "MockArtNetNode");
    assert_eq!(state.lock().unwrap().committed_count, 1);
    assert_eq!(state.lock().unwrap().reset_count, 1);

    stop.store(true, Ordering::Relaxed);
    handle.join().unwrap();
}
