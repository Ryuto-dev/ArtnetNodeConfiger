import { invoke } from "@tauri-apps/api/core";
import type {
  BackupSummary,
  BasicSettings,
  DeviceConfigBundle,
  DeviceIdentity,
  DeviceType,
  DiscoveredDevice,
  ExportedConfig,
  IpSafetyAssessment,
  NetworkInterfaceInfo,
  NodeASettings,
} from "./types";

export interface DiscoverResponse {
  devices: DiscoveredDevice[];
  logs: string[];
}

export interface DiscoverIpResponse {
  device: DiscoveredDevice | null;
  logs: string[];
}

export interface ApplyResponse {
  backup_path: string | null;
}

export async function listInterfaces(): Promise<NetworkInterfaceInfo[]> {
  return invoke("list_interfaces");
}

export async function discoverDevices(
  ifaceName: string | null,
  timeoutMs = 1500
): Promise<DiscoverResponse> {
  return invoke("discover_devices", { ifaceName, timeoutMs });
}

export async function cancelDiscovery(): Promise<void> {
  return invoke("cancel_discovery");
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

export async function validateSettingsChange(
  deviceType: DeviceType,
  original: BasicSettings,
  proposed: BasicSettings
): Promise<IpSafetyAssessment> {
  return invoke("validate_settings_change", { deviceType, original, proposed });
}

export async function applyDeviceConfig(params: {
  identity: DeviceIdentity;
  targetIp: string;
  ifaceName: string | null;
  originalBasicSettings: BasicSettings;
  basicSettings: BasicSettings | null;
  nodeASettings: NodeASettings | null;
  nodeBSettings: NodeASettings | null;
  backupSnapshot: ExportedConfig | null;
}): Promise<ApplyResponse> {
  return invoke("apply_device_config", params);
}

export async function factoryResetDevice(params: {
  identity: DeviceIdentity;
  targetIp: string;
  ifaceName: string | null;
  backupSnapshot: ExportedConfig | null;
}): Promise<ApplyResponse> {
  return invoke("factory_reset_device", params);
}

export async function listBackups(): Promise<BackupSummary[]> {
  return invoke("list_backups");
}

export async function openBackupsDir(): Promise<void> {
  return invoke("open_backups_dir");
}

export async function exportConfigFile(
  path: string,
  config: ExportedConfig
): Promise<void> {
  return invoke("export_config_file", { path, config });
}

export async function importConfigFile(path: String | string): Promise<ExportedConfig> {
  return invoke("import_config_file", { path });
}

export async function openWebConfig(ip: string): Promise<void> {
  return invoke("open_web_config", { ip });
}
