use std::fs;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use artnet_core::{
    assess_basic_settings_change, list_ipv4_interfaces, ArtNetConfigClient, BasicInfo,
    BasicSettings, DeviceIdentity, DeviceType, DiscoveredDevice, IpSafetyAssessment,
    NetworkInterfaceInfo, NodeASettings,
};
use serde::{Deserialize, Serialize};
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;

struct DiscoveryState {
    cancel_flag: Arc<AtomicBool>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceConfigBundle {
    pub device: DiscoveredDevice,
    pub basic_info: BasicInfo,
    pub basic_settings: BasicSettings,
    pub node_a_settings: NodeASettings,
    pub node_b_settings: Option<NodeASettings>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ExportedConfig {
    pub format_version: u32,
    pub device_type: String,
    pub basic_settings: BasicSettings,
    pub node_a_settings: NodeASettings,
    #[serde(default)]
    pub node_b_settings: Option<NodeASettings>,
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

#[derive(Debug, Serialize)]
pub struct ApplyResponse {
    pub backup_path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BackupSummary {
    pub path: String,
    pub filename: String,
    pub created_unix_secs: u64,
    pub device_type: String,
    pub device_name: String,
    pub active_ip: String,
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
    state: tauri::State<'_, DiscoveryState>,
    iface_name: Option<String>,
    timeout_ms: Option<u64>,
) -> Result<DiscoverResponse, String> {
    let flag = Arc::clone(&state.cancel_flag);
    flag.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        let client =
            ArtNetConfigClient::new(Duration::from_millis(timeout_ms.unwrap_or(1500)), false);
        let (devices, logs) = client.discover_with_cancel(iface_name.as_deref(), Some(&flag))?;
        Ok::<_, artnet_core::NetworkError>(DiscoverResponse { devices, logs })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cancel_discovery(state: tauri::State<'_, DiscoveryState>) -> Result<(), String> {
    state.cancel_flag.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
async fn discover_device_by_ip(
    ip: String,
    iface_name: Option<String>,
    timeout_ms: Option<u64>,
) -> Result<DiscoverIpResponse, String> {
    let addr: Ipv4Addr = ip
        .trim()
        .parse()
        .map_err(|e| format!("Invalid IPv4: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        let client =
            ArtNetConfigClient::new(Duration::from_millis(timeout_ms.unwrap_or(1500)), false);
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
        let target_iface = iface_name.as_deref().or(device.interface_name.as_deref());
        let basic_info = client
            .read_basic_info(&device.identity, Some(device.ip), target_iface)
            .map_err(|e| e.to_string())?;
        let basic_settings = client
            .read_basic_settings(&device.identity, Some(device.ip), target_iface)
            .map_err(|e| e.to_string())?;
        let node_a_settings = client
            .read_node_a_settings(&device.identity, Some(device.ip), target_iface)
            .map_err(|e| e.to_string())?;
        let node_b_settings = if device.identity.device_type.has_node_b() {
            Some(
                client
                    .read_node_b_settings(&device.identity, Some(device.ip), target_iface)
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        Ok(DeviceConfigBundle {
            device,
            basic_info,
            basic_settings,
            node_a_settings,
            node_b_settings,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn validate_settings_change(
    device_type: DeviceType,
    original: BasicSettings,
    proposed: BasicSettings,
) -> Result<IpSafetyAssessment, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ifaces = list_ipv4_interfaces().map_err(|e| e.to_string())?;
        Ok(assess_basic_settings_change(
            device_type,
            &original,
            &proposed,
            &ifaces,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn apply_device_config(
    app: tauri::AppHandle,
    identity: DeviceIdentity,
    target_ip: String,
    iface_name: Option<String>,
    original_basic_settings: BasicSettings,
    basic_settings: Option<BasicSettings>,
    node_a_settings: Option<NodeASettings>,
    node_b_settings: Option<NodeASettings>,
    backup_snapshot: Option<ExportedConfig>,
) -> Result<ApplyResponse, String> {
    let ip: Ipv4Addr = target_ip
        .trim()
        .parse()
        .map_err(|e| format!("Invalid target IPv4: {e}"))?;

    if let Some(ref proposed) = basic_settings {
        let ifaces = list_ipv4_interfaces().map_err(|e| e.to_string())?;
        let safety = assess_basic_settings_change(
            identity.device_type,
            &original_basic_settings,
            proposed,
            &ifaces,
        );
        if !safety.valid {
            let err_list: Vec<String> = safety
                .issues
                .into_iter()
                .map(|i| format!("{}: {}", i.code, i.detail))
                .collect();
            return Err(format!("Validation failed: {}", err_list.join("; ")));
        }
    }

    let backup_path = if let Some(snapshot) = backup_snapshot {
        Some(save_backup_snapshot(&app, &identity, &snapshot)?)
    } else {
        None
    };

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
        if let Some(node_b) = &node_b_settings {
            client
                .write_node_b_settings(&identity, node_b, Some(ip), iface)
                .map_err(|e| e.to_string())?;
        }
        if basic_settings.is_some() || node_a_settings.is_some() || node_b_settings.is_some() {
            client
                .commit_reboot(&identity, Some(ip), iface)
                .map_err(|e| e.to_string())?;
        }
        Ok::<_, String>(())
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(ApplyResponse { backup_path })
}

#[tauri::command]
async fn factory_reset_device(
    app: tauri::AppHandle,
    identity: DeviceIdentity,
    target_ip: String,
    iface_name: Option<String>,
    backup_snapshot: Option<ExportedConfig>,
) -> Result<ApplyResponse, String> {
    let ip: Ipv4Addr = target_ip
        .trim()
        .parse()
        .map_err(|e| format!("Invalid target IPv4: {e}"))?;

    let backup_path = if let Some(snapshot) = backup_snapshot {
        Some(save_backup_snapshot(&app, &identity, &snapshot)?)
    } else {
        None
    };

    tauri::async_runtime::spawn_blocking(move || {
        let client = ArtNetConfigClient::default();
        client
            .factory_reset(&identity, Some(ip), iface_name.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(ApplyResponse { backup_path })
}

#[tauri::command]
async fn list_backups(app: tauri::AppHandle) -> Result<Vec<BackupSummary>, String> {
    let dir = backups_dir(&app)?;
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(cfg) = serde_json::from_str::<ExportedConfig>(&text) else {
            continue;
        };
        let created_unix_secs = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        entries.push(BackupSummary {
            path: path.to_string_lossy().into_owned(),
            filename: entry.file_name().to_string_lossy().into_owned(),
            created_unix_secs,
            device_type: cfg.device_type,
            device_name: cfg.basic_settings.device_name,
            active_ip: cfg.basic_settings.active_ip.to_string(),
        });
    }
    entries.sort_by_key(|a| std::cmp::Reverse(a.created_unix_secs));
    entries.truncate(50);
    Ok(entries)
}

#[tauri::command]
async fn open_backups_dir(app: tauri::AppHandle) -> Result<(), String> {
    let dir = backups_dir(&app)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| e.to_string())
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
    let addr: Ipv4Addr = ip
        .trim()
        .parse()
        .map_err(|e| format!("Invalid IPv4: {e}"))?;
    let url = format!("http://{addr}");
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

fn backups_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let base = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(base.join("backups"))
}

fn save_backup_snapshot(
    app: &tauri::AppHandle,
    identity: &DeviceIdentity,
    snapshot: &ExportedConfig,
) -> Result<String, String> {
    let dir = backups_dir(app)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mac = identity.mac_dash_string();
    let file_path = dir.join(format!("{mac}_{secs}.json"));
    let json = serde_json::to_string_pretty(snapshot).map_err(|e| e.to_string())?;
    fs::write(&file_path, json).map_err(|e| e.to_string())?;
    Ok(file_path.to_string_lossy().into_owned())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(DiscoveryState {
            cancel_flag: Arc::new(AtomicBool::new(false)),
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            list_interfaces,
            discover_devices,
            cancel_discovery,
            discover_device_by_ip,
            read_device_config,
            validate_settings_change,
            apply_device_config,
            factory_reset_device,
            list_backups,
            open_backups_dir,
            export_config_file,
            import_config_file,
            open_web_config,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ArtNet Node Configer");
}
