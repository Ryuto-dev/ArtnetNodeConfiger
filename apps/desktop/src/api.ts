import { invoke } from "@tauri-apps/api/core";
import type {
  BasicSettings,
  DeviceConfigBundle,
  DeviceIdentity,
  DiscoveredDevice,
  ExportedConfig,
  NetworkInterfaceInfo,
  NodeASettings,
} from "./types";

export async function listInterfaces(): Promise<NetworkInterfaceInfo[]> {
  return invoke("list_interfaces");
}

export interface DiscoverResponse {
  devices: DiscoveredDevice[];
  logs: string[];
}

export interface DiscoverIpResponse {
  device: DiscoveredDevice | null;
  logs: string[];
}

export async function discoverDevices(
  ifaceName: string | null,
  timeoutMs = 1500
): Promise<DiscoverResponse> {
  return invoke("discover_devices", { ifaceName, timeoutMs });
}

export async function discoverDeviceByIp(
  ip: string,
  ifaceName: string | null,
  timeoutMs = 1500
): Promise<DiscoverIpResponse> {
  return invoke("discover_device_by_ip", { ip, ifaceName, timeoutMs });
}

export async function readDeviceConfig(
  device: DiscoveredDevice,
  ifaceName: string | null
): Promise<DeviceConfigBundle> {
  return invoke("read_device_config", { device, ifaceName });
}

export async function applyDeviceConfig(params: {
  identity: DeviceIdentity;
  targetIp: string;
  ifaceName: string | null;
  basicSettings: BasicSettings | null;
  nodeASettings: NodeASettings | null;
}): Promise<void> {
  return invoke("apply_device_config", params);
}

export async function factoryResetDevice(
  identity: DeviceIdentity,
  targetIp: string,
  ifaceName: string | null
): Promise<void> {
  return invoke("factory_reset_device", { identity, targetIp, ifaceName });
}

export async function exportConfigFile(
  path: string,
  config: ExportedConfig
): Promise<void> {
  return invoke("export_config_file", { path, config });
}

export async function importConfigFile(path: string): Promise<ExportedConfig> {
  return invoke("import_config_file", { path });
}

export async function openWebConfig(ip: string): Promise<void> {
  return invoke("open_web_config", { ip });
}
