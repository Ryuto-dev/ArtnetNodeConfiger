use std::fs;
use std::net::Ipv4Addr;
use std::time::Duration;

use artnet_core::{
    list_ipv4_interfaces, ArtNetConfigClient, BasicInfo, BasicSettings, DeviceIdentity,
    DiscoveredDevice, NetworkInterfaceInfo, NodeASettings,
};
use serde::{Deserialize, Serialize};
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceConfigBundle {
    pub device: DiscoveredDevice,
    pub basic_info: BasicInfo,
    pub basic_settings: BasicSettings,
    pub node_a_settings: NodeASettings,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ExportedConfig {
    pub format_version: u32,
    pub device_type: String,
    pub basic_settings: BasicSettings,
    pub node_a_settings: NodeASettings,
}

#[derive(Debug, Serialize)]
pub struct DiscoverResponse {
    pub devices: Vec<DiscoveredDevice>,
    pub logs: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct DiscoverIpResponse {
    pub device: Option<DiscoveredDevice>,
    pub logs: Vec<String>,
}

#[tauri::command]
async fn list_interfaces() -> Result<Vec<NetworkInterfaceInfo>, String> {
    tauri::async_runtime::spawn_blocking(list_ipv4_interfaces)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn discover_devices(
    iface_name: Option<String>,
    timeout_ms: Option<u64>,
) -> Result<DiscoverResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let client = ArtNetConfigClient::new(
            Duration::from_millis(timeout_ms.unwrap_or(1500)),
            false,
        );
        let (devices, logs) = client.discover_with_logs(iface_name.as_deref())?;
        Ok::<_, artnet_core::NetworkError>(DiscoverResponse { devices, logs })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn discover_device_by_ip(
    ip: String,
    iface_name: Option<String>,
    timeout_ms: Option<u64>,
) -> Result<DiscoverIpResponse, String> {
    let addr: Ipv4Addr = ip.trim().parse().map_err(|e| format!("Invalid IPv4: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = ArtNetConfigClient::new(
            Duration::from_millis(timeout_ms.unwrap_or(1500)),
            false,
        );
        let (device, logs) = client.discover_ip_with_logs(addr, iface_name.as_deref())?;
        Ok::<_, artnet_core::NetworkError>(DiscoverIpResponse { device, logs })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn read_device_config(
    device: DiscoveredDevice,
    iface_name: Option<String>,
) -> Result<DeviceConfigBundle, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let client = ArtNetConfigClient::default();
        let target_iface = iface_name
            .as_deref()
            .or(device.interface_name.as_deref());
        let basic_info = client
            .read_basic_info(&device.identity, Some(device.ip), target_iface)
            .map_err(|e| e.to_string())?;
        let basic_settings = client
            .read_basic_settings(&device.identity, Some(device.ip), target_iface)
            .map_err(|e| e.to_string())?;
        let node_a_settings = client
            .read_node_a_settings(&device.identity, Some(device.ip), target_iface)
            .map_err(|e| e.to_string())?;
        Ok(DeviceConfigBundle {
            device,
            basic_info,
            basic_settings,
            node_a_settings,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn apply_device_config(
    identity: DeviceIdentity,
    target_ip: String,
    iface_name: Option<String>,
    basic_settings: Option<BasicSettings>,
    node_a_settings: Option<NodeASettings>,
) -> Result<(), String> {
    let ip: Ipv4Addr = target_ip
        .trim()
        .parse()
        .map_err(|e| format!("Invalid target IPv4: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = ArtNetConfigClient::default();
        let iface = iface_name.as_deref();
        if let Some(basic) = &basic_settings {
            client
                .write_basic_settings(&identity, basic, Some(ip), iface)
                .map_err(|e| e.to_string())?;
        }
        if let Some(node_a) = &node_a_settings {
            client
                .write_node_a_settings(&identity, node_a, Some(ip), iface)
                .map_err(|e| e.to_string())?;
        }
        if basic_settings.is_some() || node_a_settings.is_some() {
            client
                .commit_reboot(&identity, Some(ip), iface)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn factory_reset_device(
    identity: DeviceIdentity,
    target_ip: String,
    iface_name: Option<String>,
) -> Result<(), String> {
    let ip: Ipv4Addr = target_ip
        .trim()
        .parse()
        .map_err(|e| format!("Invalid target IPv4: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = ArtNetConfigClient::default();
        client
            .factory_reset(&identity, Some(ip), iface_name.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn export_config_file(path: String, config: ExportedConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

#[tauri::command]
async fn import_config_file(path: String) -> Result<ExportedConfig, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_web_config(app: tauri::AppHandle, ip: String) -> Result<(), String> {
    let addr: Ipv4Addr = ip.trim().parse().map_err(|e| format!("Invalid IPv4: {e}"))?;
    let url = format!("http://{addr}");
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            list_interfaces,
            discover_devices,
            discover_device_by_ip,
            read_device_config,
            apply_device_config,
            factory_reset_device,
            export_config_file,
            import_config_file,
            open_web_config,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ArtNet Node Configer");
}
