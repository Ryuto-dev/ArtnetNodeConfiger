export interface NetworkInterfaceInfo {
  name: string;
  index: number;
  ipv4: string;
  netmask: string;
  broadcast: string | null;
}

export type DeviceType =
  | "ArtNetDmx1"
  | "ArtNetDmx2"
  | "ArtNetDmx4"
  | "ArtNetDmx8"
  | "ArtNetDmxEm"
  | "ArtNetRdmEm"
  | "ArtNetWifiModule"
  | "Wf10"
  | { Unknown: number };

export interface DeviceIdentity {
  device_type: DeviceType;
  reserved: number[];
  mac: number[];
}

export interface DiscoveredDevice {
  identity: DeviceIdentity;
  ip: string;
  interface_name: string | null;
}

export interface BasicInfo {
  serial_number: number;
  firmware_version: string;
  hardware_version: string;
  module_name: string;
  node_a_mac: number[];
  node_b_mac: number[];
}

export type DmxHoldTime =
  | "Forever"
  | "Minutes10"
  | "Minutes5"
  | "Seconds60"
  | "Seconds30"
  | "Seconds10"
  | "Off";

export type DisplayHoldTime =
  | "AlwaysOn"
  | "Seconds10"
  | "Seconds30"
  | "Minutes1"
  | "Minutes2";

export type IpMode = "Auto2x" | "Auto10x" | "Dhcp" | "Custom";

export interface BasicSettings {
  device_name: string;
  dmx_hold_time: DmxHoldTime;
  display_hold_time: DisplayHoldTime;
  reserved_22: number;
  ip_mode: IpMode;
  active_ip: string;
  active_subnet_mask: string;
  active_gateway: string;
  custom_ip: string;
  custom_subnet_mask: string;
  custom_gateway: string;
  node_b_active_net: number[];
  node_b_custom_net: number[];
  trailing_padding: number[];
}

export type PortMode = "Input" | "Output";
export type MergeMode = "Off" | "Htp" | "Ltp" | "Backup";

export interface DmxPortConfig {
  mode: PortMode;
  reserved_1: number;
  universe: number;
  frame_rate: number;
  merge: MergeMode;
  reserved_5_6: number[];
  unicast_enabled: boolean;
  unicast_ip: string;
}

export interface NodeASettings {
  ports: DmxPortConfig[];
  trailing: number[];
}

export interface DeviceConfigBundle {
  device: DiscoveredDevice;
  basic_info: BasicInfo;
  basic_settings: BasicSettings;
  node_a_settings: NodeASettings;
  node_b_settings: NodeASettings | null;
}

export interface ExportedConfig {
  format_version: number;
  device_type: string;
  basic_settings: BasicSettings;
  node_a_settings: NodeASettings;
  node_b_settings?: NodeASettings | null;
}

export type IssueSeverity = "Error" | "Warning";

export interface ValidationIssue {
  severity: IssueSeverity;
  code: string;
  detail: string;
}

export interface IpSafetyAssessment {
  valid: boolean;
  ip_changed: boolean;
  reachable_from_host: boolean;
  suggested_host_ip: string | null;
  issues: ValidationIssue[];
}

export interface BackupSummary {
  path: string;
  filename: string;
  created_unix_secs: number;
  device_type: string;
  device_name: string;
  active_ip: string;
}

export function formatDeviceType(dt: DeviceType): string {
  if (typeof dt === "string") {
    switch (dt) {
      case "ArtNetDmx1":
        return "ArtNet-DMX1";
      case "ArtNetDmx2":
        return "ArtNet-DMX2";
      case "ArtNetDmx4":
        return "ArtNet-DMX4";
      case "ArtNetDmx8":
        return "ArtNet-DMX8";
      case "ArtNetDmxEm":
        return "ArtNet-DMX-EM";
      case "ArtNetRdmEm":
        return "ArtNet-RDM-EM";
      case "ArtNetWifiModule":
        return "ARTNET-WIFI-MODULE";
      case "Wf10":
        return "WF-10";
    }
  }
  return `Unknown(0x${dt.Unknown.toString(16).toUpperCase().padStart(8, "0")})`;
}

export function nodeAPortCount(dt: DeviceType): number {
  if (dt === "ArtNetDmx1" || dt === "ArtNetDmxEm" || dt === "ArtNetRdmEm") return 1;
  if (dt === "ArtNetDmx2") return 2;
  return 4;
}

export function hasNodeB(dt: DeviceType): boolean {
  return dt === "ArtNetDmx8";
}

export function hasRdm(dt: DeviceType): boolean {
  return dt === "ArtNetRdmEm";
}

export function formatMac(mac: number[], sep = ":"): string {
  return mac.map((b) => b.toString(16).toUpperCase().padStart(2, "0")).join(sep);
}

export function isValidIpv4(ip: string): boolean {
  const parts = ip.trim().split(".");
  if (parts.length !== 4) return false;
  return parts.every((p) => {
    if (!/^\d{1,3}$/.test(p)) return false;
    const n = Number(p);
    return n >= 0 && n <= 255;
  });
}

export function parseIpv4Bytes(ip: string): number[] | null {
  if (!isValidIpv4(ip)) return null;
  return ip.trim().split(".").map(Number);
}

export function bytesToIpv4(bytes: number[], offset = 0): string {
  return `${bytes[offset] ?? 0}.${bytes[offset + 1] ?? 0}.${bytes[offset + 2] ?? 0}.${bytes[offset + 3] ?? 0}`;
}

export function formatUniverseSubNet(universe: number): string {
  const clamped = Math.max(0, Math.min(255, universe));
  const sub = ((clamped >> 4) & 0x0f).toString(16).toUpperCase();
  const uni = (clamped & 0x0f).toString(16).toUpperCase();
  return `${sub}-${uni}`;
}
