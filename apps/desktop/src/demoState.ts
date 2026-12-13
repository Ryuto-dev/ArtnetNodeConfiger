import type { Locale } from "./i18n";
import type {
  BasicInfo,
  BasicSettings,
  DiscoveredDevice,
  IpSafetyAssessment,
  NetworkInterfaceInfo,
  NodeASettings,
} from "./types";

export type DemoScenarioName = "basic-en" | "ports-ja" | "ip-safety";

export interface DemoLogEntry {
  id: number;
  time: string;
  level: "info" | "success" | "error";
  message: string;
}

export interface DemoState {
  locale: Locale;
  interfaces: NetworkInterfaceInfo[];
  selectedIface: string;
  devices: DiscoveredDevice[];
  deviceStatus: Record<string, "ok" | "loaded" | "error">;
  selectedMac: string;
  activeTab: "basic" | "nodeA" | "nodeB";
  basicInfo: BasicInfo;
  origBasic: BasicSettings;
  draftBasic: BasicSettings;
  origNodeA: NodeASettings;
  draftNodeA: NodeASettings;
  logs: DemoLogEntry[];
  logsOpen: boolean;
  ipSafetyModal: IpSafetyAssessment | null;
}

const DEMO_INTERFACES: NetworkInterfaceInfo[] = [
  {
    name: "en4",
    index: 4,
    ipv4: "2.100.10.2",
    netmask: "255.0.0.0",
    broadcast: "2.255.255.255",
  },
  {
    name: "en0",
    index: 1,
    ipv4: "192.0.2.10",
    netmask: "255.255.255.0",
    broadcast: "192.0.2.255",
  },
];

const DEMO_DEVICES: DiscoveredDevice[] = [
  {
    identity: {
      device_type: "ArtNetDmx4",
      reserved: [0, 0, 0x90, 0x10, 0x51, 0, 0],
      mac: [0x00, 0x00, 0x5e, 0x00, 0x53, 0x01],
    },
    ip: "2.100.10.1",
    interface_name: "en4",
  },
  {
    identity: {
      device_type: "ArtNetDmx8",
      reserved: [0, 0, 0x90, 0x10, 0x51, 0, 0],
      mac: [0x00, 0x00, 0x5e, 0x00, 0x53, 0x02],
    },
    ip: "2.100.10.20",
    interface_name: "en4",
  },
];

const DEMO_BASIC_INFO: BasicInfo = {
  serial_number: 1000240001,
  firmware_version: "ArtDmx4-V3.4",
  hardware_version: "A1",
  module_name: "ArtNet-DMX",
  node_a_mac: [0x00, 0x00, 0x5e, 0x00, 0x53, 0x01],
  node_b_mac: [0, 0, 0, 0, 0, 0],
};

const DEMO_BASIC_SETTINGS: BasicSettings = {
  device_name: "Stage-FOH-DMX4",
  dmx_hold_time: "Forever",
  display_hold_time: "Minutes2",
  reserved_22: 0,
  ip_mode: "Custom",
  active_ip: "2.100.10.1",
  active_subnet_mask: "255.0.0.0",
  active_gateway: "0.0.0.0",
  custom_ip: "2.100.10.1",
  custom_subnet_mask: "255.0.0.0",
  custom_gateway: "0.0.0.0",
  node_b_active_net: Array(12).fill(0),
  node_b_custom_net: Array(12).fill(0),
  trailing_padding: Array(12).fill(0),
};

const DEMO_NODE_A: NodeASettings = {
  ports: [
    {
      mode: "Output",
      reserved_1: 0xff,
      universe: 0,
      frame_rate: 35,
      merge: "Off",
      reserved_5_6: [0xff, 0xff],
      unicast_enabled: false,
      unicast_ip: "2.255.255.255",
    },
    {
      mode: "Output",
      reserved_1: 0xff,
      universe: 1,
      frame_rate: 35,
      merge: "Htp",
      reserved_5_6: [0xff, 0xff],
      unicast_enabled: false,
      unicast_ip: "2.255.255.255",
    },
    {
      mode: "Output",
      reserved_1: 0xff,
      universe: 2,
      frame_rate: 40,
      merge: "Off",
      reserved_5_6: [0xff, 0xff],
      unicast_enabled: true,
      unicast_ip: "2.100.10.50",
    },
    {
      mode: "Input",
      reserved_1: 0xff,
      universe: 3,
      frame_rate: 35,
      merge: "Off",
      reserved_5_6: [0xff, 0xff],
      unicast_enabled: false,
      unicast_ip: "2.255.255.255",
    },
  ],
  trailing: [0x0a, 0x01],
};

const DEMO_LOGS: DemoLogEntry[] = [
  {
    id: 4,
    time: "14:22:05",
    level: "success",
    message: "Loaded config for ArtNet-DMX4 (00:00:5E:00:53:01 @ 2.100.10.1).",
  },
  {
    id: 3,
    time: "14:22:04",
    level: "success",
    message: "[RX <- 2.100.10.1:4096] 24 bytes (ArtNet-DMX4 00:00:5E:00:53:01)",
  },
  {
    id: 2,
    time: "14:22:04",
    level: "info",
    message: "[TX iface=en4 -> 2.255.255.255:63879] Search broadcast (8 bytes)",
  },
  {
    id: 1,
    time: "14:22:01",
    level: "info",
    message: "Detected 2 active IPv4 interface(s).",
  },
];

export function buildDemoState(scenario: string): DemoState {
  const base: DemoState = {
    locale: "en",
    interfaces: DEMO_INTERFACES,
    selectedIface: "en4",
    devices: DEMO_DEVICES,
    deviceStatus: {
      "00:00:5E:00:53:01": "loaded",
      "00:00:5E:00:53:02": "ok",
    },
    selectedMac: "00:00:5E:00:53:01",
    activeTab: "basic",
    basicInfo: DEMO_BASIC_INFO,
    origBasic: JSON.parse(JSON.stringify(DEMO_BASIC_SETTINGS)),
    draftBasic: JSON.parse(JSON.stringify(DEMO_BASIC_SETTINGS)),
    origNodeA: JSON.parse(JSON.stringify(DEMO_NODE_A)),
    draftNodeA: JSON.parse(JSON.stringify(DEMO_NODE_A)),
    logs: DEMO_LOGS,
    logsOpen: true,
    ipSafetyModal: null,
  };

  if (scenario === "ports-ja") {
    return {
      ...base,
      locale: "ja",
      activeTab: "nodeA",
      logsOpen: false,
    };
  }

  if (scenario === "ip-safety") {
    const modifiedBasic: BasicSettings = {
      ...JSON.parse(JSON.stringify(DEMO_BASIC_SETTINGS)),
      custom_ip: "10.0.1.50",
      custom_subnet_mask: "255.255.255.0",
      custom_gateway: "10.0.1.1",
    };
    return {
      ...base,
      locale: "en",
      activeTab: "basic",
      logsOpen: false,
      draftBasic: modifiedBasic,
      ipSafetyModal: {
        valid: true,
        ip_changed: true,
        reachable_from_host: false,
        suggested_host_ip: "10.0.1.2 / 255.255.255.0",
        issues: [
          {
            severity: "Warning",
            code: "CrossSubnet",
            detail:
              "New node IP 10.0.1.50/24 is outside the current Mac interface subnet (2.100.10.2/8). After reboot, change your Mac Ethernet IP to reach the node.",
          },
          {
            severity: "Warning",
            code: "AutoBackup",
            detail:
              "A local JSON backup of the current configuration will be saved automatically before applying this IP change.",
          },
        ],
      },
    };
  }

  return base;
}
